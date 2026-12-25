#!/usr/bin/env perl
# Measures test coverage and known vulnerabilities, and writes the pills under the title of README.md anew.
#
#   perl tools/scan-pills.pl
#
# There is no CI service, so nothing measures these values by itself. The README names the day and the commit, which is
# one of main: a squash merge would make a commit of a branch disappear. So a branch that changes the code is refused.
# It needs cargo-audit, cargo-llvm-cov and the rustup component llvm-tools, and no uncommitted changes.
# When one measurement fails, nothing is written. CARGO_BUILD_JOBS limits the load of the build.
# With SONAR_HOST_URL and SONAR_TOKEN set it also scans with a SonarQube server on this computer, and without them the
# pills of Sonar are left out. docs/process/scans.md says how to set all of this up, and why there is no pill of Wiz.
use strict;
use warnings;
use File::Basename qw(dirname);
use File::Path qw(make_path);
use JSON::PP qw(decode_json);
use POSIX qw(floor);

chdir dirname(__FILE__) . '/..' or die "Not measured: the project folder cannot be opened.\n";
$ENV{PATH} .= join '', map { ":$_" } grep { -d } "$ENV{HOME}/.cargo/bin", '/c/Program Files/nodejs';
# A user of cargo or git can have colours forced on, which would end up in what is read here.
delete @ENV{qw(CARGO_TERM_COLOR FORCE_COLOR)};
my ($images, $work) = ('docs/images/pills', 'target/scan');
sub stop { die "Not measured: $_[0]\n" }
sub slurp { my ($file) = @_; open my $f, '<', $file or stop("$file cannot be read."); local $/; my $all = <$f>; $all =~ s/\r\n/\n/g; $all }
sub spew { my ($file, $text) = @_; open my $f, '>', $file or stop("$file cannot be written."); print $f $text; close $f or stop("$file cannot be written.") }

# The scanner sends the source to that server, so it has to be this computer.
my $sonar = $ENV{SONAR_HOST_URL};
stop('SONAR_HOST_URL is not a server on this computer (http://127.0.0.1:<port>).') if defined $sonar && $sonar !~ m{^http://127\.0\.0\.1:\d+$};
stop('SONAR_HOST_URL is set and SONAR_TOKEN is not.') if defined $sonar && !$ENV{SONAR_TOKEN};

my $changes = `git status --porcelain`;
stop('git does not answer.') if $?;
stop('there are uncommitted or untracked files, and the pills name a commit.') if length $changes;
chomp(my $commit = `git merge-base origin/main HEAD`);
stop('git finds no commit that this branch has in common with origin/main.') if $? || $commit !~ /^[0-9a-f]{40}$/;
system("git diff --quiet $commit HEAD -- crates src src-tauri Cargo.toml Cargo.lock package.json package-lock.json") == 0 or stop('this branch changes the code or its packages. Merge that first.');
$commit = substr $commit, 0, 7;

# ---------------------------------------------------------------- known vulnerabilities
# Both tools answer with an error code when they find one, so the answer itself is what counts.
sub ask { my ($command) = @_; my $text = `$command`; my $answer = eval { decode_json($text) }; stop("'$command' gave no answer that can be read.") unless ref $answer eq 'HASH'; $answer }
my $crates = ask('cargo audit --json')->{vulnerabilities}{count};
my $packages = ask('npm audit --json')->{metadata}{vulnerabilities}{total};
for my $count ($crates, $packages) { stop('an audit names no number of vulnerabilities.') unless defined $count && $count =~ /^\d+$/ }

# ---------------------------------------------------------------- coverage
make_path($work);
unlink "$work/rust.info", "$work/ui/lcov.info";
# Vitest empties the folder it writes to, so it has one of its own.
sub run { my ($command) = @_; system($command) == 0 or stop("'$command' failed.") }
run("cargo llvm-cov --locked --workspace --lcov --output-path $work/rust.info");
# --no: what is not installed is not fetched, because it would be another version than the locked one.
run("npx --no -- vitest run --coverage --coverage.provider=istanbul --coverage.reporter=lcovonly --coverage.reportsDirectory=$work/ui '--coverage.include=src/**/*.{ts,tsx}'");

# Rust keeps unit tests in the file they test. Their lines always run, and would make the coverage look better than it is.
# rustfmt puts the end of an item at the indentation of its attribute.
sub test_lines {
  my @lines = split /\n/, slurp($_[0]);
  my (%test, $indent);
  my $only_tests = qr/test|all\((?:[^()]*,\s*)?test\s*(?:,[^()]*)?\)/;
  for my $i (0 .. $#lines) {
    $indent = $1 if !defined $indent && $lines[$i] =~ /^(\s*)#\[cfg\((?:$only_tests)\)\]\s*$/;
    next unless defined $indent;
    $test{$i + 1} = 1;
    undef $indent if $lines[$i] =~ /^$indent(?:\}|[^\s#\/}].*[;}]\s*$)/;
  }
  \%test;
}
sub coverage {
  my ($file, $kept) = @_;   # the lines that count are also written to $kept, for Sonar
  my ($hit, $found, $skip, $out) = (0, 0, {}, '');
  for (split /\n/, slurp($file)) {
    if (/^SF:(.*)/) { (my $source = $1) =~ s{\\}{/}g; $skip = $source =~ m{(^|/)crates/test-server/} ? undef : $source =~ /\.rs$/ ? test_lines($source) : {}; $out .= "SF:$source\n" if $skip }
    elsif (/^DA:(\d+),(\d+)/) { next if !$skip || $skip->{$1}; $found++; $hit++ if $2; $out .= "$_\n" }
    elsif (/^end_of_record/ && $skip) { $out .= "$_\n" }
  }
  stop("$file holds no lines.") unless $found;
  spew($kept, $out) if $kept;
  # Never rounded up.
  my $percent = sprintf '%.1f%%', floor(1000 * $hit / $found) / 10;
  print "$file: $hit of $found lines, $percent\n";
  $percent;
}
my @pills = (
  ['coverage-rust', 'Rust line coverage', coverage("$work/rust.info", "$work/rust-code.info")],
  ['coverage-ui',   'UI line coverage',   coverage("$work/ui/lcov.info")],
  ['cargo-audit',   'cargo audit',        "$crates known vulnerabilities"],
  ['npm-audit',     'npm audit',          "$packages known vulnerabilities"],
);
$_->[2] =~ s/^1 known vulnerabilities$/1 known vulnerability/ for @pills;

# ---------------------------------------------------------------- Sonar
# The settings of the scan are in sonar-project.properties. The server works on the result after the scanner has ended.
# curl gets the token on its standard input, never on a command line, and asks no proxy.
sub sonar { ask(qq(printf 'user = "%s:"' "\$SONAR_TOKEN" | curl -q -sS --noproxy '*' -K - '$sonar/api/$_[0]')) }
if ($sonar) {
  run('sonar-scanner');
  my ($task) = slurp("$work/sonar/report-task.txt") =~ /^ceTaskId=([\w-]+)$/m or stop('the scanner names no task.');
  my $status = '';
  for (1 .. 60) { $status = sonar("ce/task?id=$task")->{task}{status} // ''; last unless $status =~ /^(PENDING|IN_PROGRESS)$/; sleep 2 }
  stop("SonarQube did not finish the scan: $status.") unless $status eq 'SUCCESS';
  my $measures = sonar('measures/component?component=mc-launcher&metricKeys=coverage,bugs,vulnerabilities,code_smells')->{component}{measures};
  my %is = map { $_->{metric} => $_->{value} } @{$measures // []};
  for (qw(coverage bugs vulnerabilities code_smells)) { stop("SonarQube names no $_.") unless defined $is{$_} && $is{$_} =~ /^\d+(\.\d+)?$/ }
  my $count = sub { "$is{$_[0]} " . ($is{$_[0]} == 1 ? $_[1] : $_[2]) };
  push @pills, ['sonar-coverage', 'Sonar coverage', "$is{coverage}%"],
    ['sonar-findings', 'Sonar', join ', ', $count->('bugs', 'bug', 'bugs'), $count->('vulnerabilities', 'vulnerability', 'vulnerabilities'), $count->('code_smells', 'code smell', 'code smells')];
}

# ---------------------------------------------------------------- the pictures and the README
sub width { my ($text) = @_; my $w = 0; $w += /[mwMW%]/ ? 10 : /[iljftI. ]/ ? 4.2 : /[A-Z]/ ? 7.6 : 6.8 for split //, $text; int($w + 0.5) }
sub picture {
  my ($label, $value) = @_;
  my ($l, $v) = (width($label), width($value));
  my ($left, $right) = ($l + 16, $v + 16);
  my $all = $left + $right;
  my ($x, $y) = ($left / 2, $left + $right / 2);
  return <<"SVG";
<svg xmlns="http://www.w3.org/2000/svg" width="$all" height="20" role="img" aria-label="$label: $value">
  <title>$label: $value</title>
  <clipPath id="r"><rect width="$all" height="20" rx="10"/></clipPath>
  <g clip-path="url(#r)"><rect width="$left" height="20" fill="#3b3b46"/><rect x="$left" width="$right" height="20" fill="#5b4a9e"/></g>
  <g fill="#fff" text-anchor="middle" font-family="Verdana,Geneva,DejaVu Sans,sans-serif" font-size="11">
    <text x="$x" y="14" textLength="$l">$label</text><text x="$y" y="14" textLength="$v">$value</text>
  </g>
</svg>
SVG
}
my $readme = slurp('README.md');
my @months = qw(Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec);
my @now = localtime;
my $day = "$now[3] $months[$now[4]] " . ($now[5] + 1900);
my $block = join('', map { "![$_->[1]: $_->[2]]($images/$_->[0].svg)\n" } @pills)
  . "\nMeasured by hand on $day, for the code of commit `$commit`. Lines of tests are not counted.\n";
$readme =~ s/(<!-- pills: [^\n]*-->\n).*?(<!-- end of pills -->)/$1$block$2/s or stop('README.md has no place for the pills.');
make_path($images);
unlink glob "$images/*.svg";   # a pill that was not measured this time must not stay
spew("$images/$_->[0].svg", picture($_->[1], $_->[2])) for @pills;
spew('README.md', $readme);
print "The pills are written for commit $commit. Commit README.md and $images.\n";
