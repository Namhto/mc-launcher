#!/usr/bin/perl
# Reads the backlog from Trello, where it lives. This script never changes the board.
#
#   perl trello-backlog.pl summary            cards per list, and stories, sizes and days per milestone
#   perl trello-backlog.pl check              the rules the backlog keeps (see below); exit code 1 when one is broken
#   perl trello-backlog.pl show E2-3 E6-7     whole stories: status, goal, dependencies, acceptance criteria
#   perl trello-backlog.pl find <words>       stories whose title, goal or criteria contain the words
#   perl trello-backlog.pl json               everything as JSON on standard output
#   add  --board <id or link>  for another board than the one below
#
# Credentials: TRELLO_KEY and TRELLO_TOKEN in the environment, or a file ~/.trello-mc-launcher with the lines
#   TRELLO_KEY=...
#   TRELLO_TOKEN=...
# They are passed to curl on its standard input, never on a command line, and never printed.
#
# The board is the only copy of the backlog: there is no local backlog file, and nothing here writes to Trello.
# How the board is read:
#   list            the status of a story: Backlog, Ready, In progress, In review, Done. The list Milestones holds one card per milestone.
#   card name       "E2-3 Settings screen, first version": story id, then title
#   labels          one "M1 Play vanilla" (milestone) and one "E2 Simple by default" (epic) per story
#   description     the goal first, then lines "**Size:** S", "**Depends on:**" with one "- [E1-6 ...](link)" per story, "**Mockup:** ...#artboard-Name"
#   checklist       the acceptance criteria
# Rules checked: ids are unique and numbered 1..n without gaps inside an epic; a story has exactly one milestone and one epic label;
# an epic sits in one milestone and epics follow the milestone order; a story depends only on earlier stories that exist;
# every story has a size and at least one acceptance criterion.
use strict; use warnings;
use JSON::PP; use IPC::Open2; use Encode qw(encode);

my $BOARD = 'PGuyKfqV';
my @args = @ARGV; my @rest;
while (@args) { my $x = shift @args; if ($x eq '--board') { $BOARD = shift @args; } else { push @rest, $x; } }
$BOARD = $1 if $BOARD =~ m{trello\.com/b/([A-Za-z0-9]+)};
my $cmd = shift(@rest) // 'summary';
my $J = JSON::PP->new->utf8;
binmode(STDOUT, ':encoding(UTF-8)');

my ($KEY, $TOKEN) = ($ENV{TRELLO_KEY}, $ENV{TRELLO_TOKEN});
unless ($KEY && $TOKEN) {
  my $home = $ENV{USERPROFILE} || $ENV{HOME} || '.';
  if (open(my $c, '<', "$home/.trello-mc-launcher")) { while (<$c>) { s/\r?\n$//; $KEY = $1 if /^\s*TRELLO_KEY\s*=\s*(\S+)/; $TOKEN = $1 if /^\s*TRELLO_TOKEN\s*=\s*(\S+)/; } close $c; }
}
die "No credentials: set TRELLO_KEY and TRELLO_TOKEN, or write them to ~/.trello-mc-launcher\n" unless $KEY && $TOKEN;

sub cfgq { my $v = shift; $v =~ s/\\/\\\\/g; $v =~ s/"/\\"/g; $v =~ s/\n/\\n/g; $v =~ s/\r/\\r/g; $v =~ s/\t/\\t/g; return $v; }
sub get {
  my ($path, %p) = @_;
  for my $try (1 .. 5) {
    my $cfg = qq{url = "https://api.trello.com/1$path"\nget\n};
    $cfg .= 'data-urlencode = "' . cfgq("$_=$p{$_}") . qq{"\n} for sort keys %p;
    $cfg .= 'data-urlencode = "' . cfgq("key=$KEY") . qq{"\n} . 'data-urlencode = "' . cfgq("token=$TOKEN") . qq{"\n};
    my $pid = open2(my $out, my $in, 'curl', '-s', '-K', '-', '-A', 'backlog-reader/0.1', '-w', '\n%{http_code}', '--stderr', '/dev/null');
    print $in encode('UTF-8', $cfg); close $in;
    my $res = do { local $/; <$out> }; close $out; waitpid($pid, 0);
    $res //= ''; my $code = $res =~ s/\n(\d{3})$// ? $1 : 0;
    return $J->decode($res) if $code == 200;
    if ($code == 429 || $code >= 500 || $code == 0) { sleep(2 * $try); next; }
    die "Trello answered $code to $path: " . substr($res, 0, 200) . "\n";
  }
  die "Trello kept refusing $path\n";
}

# ------------------------------------------------------------------ read the board
my $board = get("/boards/$BOARD", fields => 'id,name,shortUrl');
my @lists = sort { $a->{pos} <=> $b->{pos} } @{ get("/boards/$board->{id}/lists", fields => 'name,pos', filter => 'open') };
my %listname = map { $_->{id} => $_->{name} } @lists;
my %labelname = map { $_->{id} => $_->{name} } @{ get("/boards/$board->{id}/labels", fields => 'name', limit => 1000) };
my $cards = get("/boards/$board->{id}/cards", fields => 'name,desc,idList,idLabels,pos,shortUrl', filter => 'open');
my %items;
for my $cl (@{ get("/boards/$board->{id}/checklists", fields => 'name,idCard,pos', checkItems => 'all', checkItem_fields => 'name,pos,state') }) {
  push @{ $items{$cl->{idCard}} }, map { { text => $_->{name}, done => ($_->{state} eq 'complete' ? JSON::PP::true : JSON::PP::false) } } sort { $a->{pos} <=> $b->{pos} } @{$cl->{checkItems}};
}
my %STATUS = ('Backlog' => 'backlog', 'Ready' => 'ready', 'In progress' => 'doing', 'In review' => 'review', 'Done' => 'done');
my (@S, @MS, @OTHER, %EPGOAL, @problems);
for my $c (@$cards) {
  my $list = $listname{$c->{idList}} // '?';
  my @lb = map { $labelname{$_} // '' } @{$c->{idLabels}};
  if ($c->{name} =~ /^(E(\d+)-(\d+)) (.+)$/) {
    my ($id, $e, $n, $t) = ($1, $2, $3, $4);
    my @m = grep { /^M\d+ / } @lb; my @ep = grep { /^E\d+ / } @lb;
    my $d = $c->{desc} // '';
    my ($goal) = $d =~ /^(.*?)(?:\n\n\*\*Size|\n\*\*Size|\z)/s; $goal //= ''; $goal =~ s/\s+$//;
    my ($size) = $d =~ /\*\*Size:\*\*\s*([SML])\b/;
    my ($depblock) = $d =~ /\*\*Depends on:\*\*\n((?:- .*\n?)*)/; my @deps = defined $depblock ? $depblock =~ /^- \[?(E\d+-\d+)\b/mg : ();
    my ($screen) = $d =~ /\*\*Mockup:\*\*.*#artboard-(\w+)/;
    push @S, { id => $id, e => $e + 0, n => $n + 0, t => $t, g => $goal, size => $size, deps => \@deps, screen => $screen, status => $STATUS{$list}, list => $list,
               ms_labels => \@m, epic_labels => \@ep, ms => (@m == 1 ? ($m[0] =~ /^(M\d+)/)[0] : undef), epic => (@ep == 1 ? ($ep[0] =~ /^(E\d+)/)[0] : undef),
               ac => $items{$c->{id}} // [], url => $c->{shortUrl}, pos => $c->{pos} };
  } elsif ($c->{name} =~ /^(M\d+) (.+)$/ && $list eq 'Milestones') {
    my ($id, $name) = ($1, $2); my $d = $c->{desc} // '';
    my ($exit) = $d =~ /\*\*Done when\.\*\*\s*(.*)/;
    while ($d =~ /^- \*\*(E\d+) (.*?)\.\*\* (.*)$/mg) { $EPGOAL{$1} = { name => $2, goal => $3 }; }
    push @MS, { id => $id, name => $name, exit => $exit // '', url => $c->{shortUrl} };
  } else { push @OTHER, { name => $c->{name}, list => $list }; }
}
@S = sort { $a->{e} <=> $b->{e} || $a->{n} <=> $b->{n} } @S;
@MS = sort { $a->{id} cmp $b->{id} } @MS;
my %st = map { $_->{id} => $_ } @S;
my %epname; for my $s (@S) { for (@{$s->{epic_labels}}) { /^(E\d+) (.*)$/ and $epname{$1} = $2; } }
my @EP = map { { id => $_, name => $epname{$_}, goal => ($EPGOAL{$_} ? $EPGOAL{$_}{goal} : '') } } sort { ($a =~ /(\d+)/)[0] <=> ($b =~ /(\d+)/)[0] } keys %epname;
my %R = (S => [1, 2], M => [3, 5], L => [5, 10]);
sub sizes { my %c = (S => 0, M => 0, L => 0); $c{$_->{size} // '?'}++ for @_; return "$c{S} S, $c{M} M, $c{L} L"; }
sub days  { my ($lo, $hi) = (0, 0); for (@_) { my $r = $R{$_->{size} // ''} or next; $lo += $r->[0]; $hi += $r->[1]; } return "$lo to $hi"; }

# ------------------------------------------------------------------ commands
if ($cmd eq 'summary') {
  print "$board->{name}  $board->{shortUrl}\n\n";
  my %per; $per{$_->{list}}++ for @S;
  print "Stories per list: ", join(' | ', map { "$_->{name} " . ($per{$_->{name}} // 0) } grep { $_->{name} ne 'Milestones' } @lists), "\n";
  my $crit = 0; my $done = 0; for my $s (@S) { $crit += @{$s->{ac}}; $done += grep { $_->{done} } @{$s->{ac}}; }
  print scalar(@S), " stories, ", scalar(@EP), " epics, ", scalar(@MS), " milestones, $crit acceptance criteria ($done ticked)\n\n";
  for my $m (@MS, { id => undef, name => 'All milestones' }) {
    my @l = defined $m->{id} ? grep { ($_->{ms} // '') eq $m->{id} } @S : @S;
    my $d = grep { ($_->{status} // '') eq 'done' } @l;
    printf "%-34s %3d stories  %-18s %10s days  %d done\n", (defined $m->{id} ? "$m->{id} $m->{name}" : $m->{name}), scalar(@l), sizes(@l), days(@l), $d;
  }
  print "\nCards that are not stories or milestones: ", scalar(@OTHER), (@OTHER ? " (" . join('; ', map { "$_->{name} in $_->{list}" } @OTHER[0 .. ($#OTHER > 4 ? 4 : $#OTHER)]) . ")" : ''), "\n";
}
elsif ($cmd eq 'check') {
  my (%seen, %epms, %max, @bad);
  for my $s (@S) {
    push @bad, "$s->{id}: on the board more than once" if $seen{$s->{id}}++;
    push @bad, "$s->{id}: in list $s->{list}, which is not a status" unless $s->{status};
    push @bad, "$s->{id}: " . scalar(@{$s->{ms_labels}}) . " milestone labels" unless @{$s->{ms_labels}} == 1;
    push @bad, "$s->{id}: " . scalar(@{$s->{epic_labels}}) . " epic labels" unless @{$s->{epic_labels}} == 1;
    push @bad, "$s->{id}: epic label $s->{epic} does not match its id" if $s->{epic} && $s->{epic} ne "E$s->{e}";
    push @bad, "$s->{id}: no size" unless $s->{size};
    push @bad, "$s->{id}: no goal" unless length $s->{g};
    push @bad, "$s->{id}: no acceptance criteria" unless @{$s->{ac}};
    $epms{"E$s->{e}"}{$s->{ms}}++ if $s->{ms};
    for my $d (@{$s->{deps}}) {
      my $o = $st{$d}; if (!$o) { push @bad, "$s->{id}: depends on $d, which is not on the board"; next; }
      push @bad, "$s->{id}: depends on $d, which comes later" unless $o->{e} < $s->{e} || ($o->{e} == $s->{e} && $o->{n} < $s->{n});
    }
  }
  my %byep; push @{ $byep{$_->{e}} }, $_->{n} for @S;
  for my $e (sort { $a <=> $b } keys %byep) { my @n = sort { $a <=> $b } @{$byep{$e}}; my %u = map { $_ => 1 } @n;
    push @bad, "E$e: story numbers have a gap (" . join(' ', @n) . ")" unless keys(%u) == $n[-1] && $n[0] == 1; }
  my @eps = sort { $a <=> $b } keys %byep; push @bad, "epic numbers have a gap" unless !@eps || ($eps[0] == 1 && $eps[-1] == @eps);
  my $last = '';
  for my $e (@eps) { my @m = sort keys %{ $epms{"E$e"} || {} };
    push @bad, "E$e: stories in " . scalar(@m) . " milestones (@m)" unless @m == 1;
    if (@m == 1) { push @bad, "E$e: is in $m[0], before the milestone of the epic ahead of it ($last)" if $m[0] lt $last; $last = $m[0]; } }
  my %mcard = map { $_->{id} => 1 } @MS;
  for my $m (sort keys %{{ map { ($_->{ms} // '') => 1 } @S }}) { push @bad, "$m: no card in the Milestones list" if $m && !$mcard{$m}; }
  print scalar(@S), " stories, ", scalar(@EP), " epics, ", scalar(@MS), " milestones read from $board->{name}\n";
  print @bad ? "BROKEN RULES " . scalar(@bad) . "\n" . join("\n", map { "  $_" } @bad) . "\n" : "CHECK OK\n";
  exit(@bad ? 1 : 0);
}
elsif ($cmd eq 'show') {
  die "show needs story ids, for example: show E2-3\n" unless @rest;
  for my $id (@rest) {
    my $s = $st{$id} or do { print "$id: not on the board\n\n"; next; };
    print "$s->{id} $s->{t}\n  $s->{list} | ", join(', ', @{$s->{ms_labels}}, @{$s->{epic_labels}}), " | size ", ($s->{size} // '?'), ($s->{screen} ? " | mockup $s->{screen}" : ''), "\n  $s->{url}\n  $s->{g}\n";
    print "  depends on: ", join(', ', @{$s->{deps}}), "\n" if @{$s->{deps}};
    my @next = map { $_->{id} } grep { my $o = $_; grep { $_ eq $id } @{$o->{deps}} } @S; print "  needed by:  ", join(', ', @next), "\n" if @next;
    print "  [", ($_->{done} ? 'x' : ' '), "] $_->{text}\n" for @{$s->{ac}};
    print "\n";
  }
}
elsif ($cmd eq 'find') {
  my @w = map { lc } @rest; die "find needs a word\n" unless @w;
  for my $s (@S) { my $hay = lc join(' ', $s->{id}, $s->{t}, $s->{g}, map { $_->{text} } @{$s->{ac}});
    print "$s->{id} [$s->{list}] $s->{t}\n" unless grep { index($hay, $_) < 0 } @w; }
}
elsif ($cmd eq 'json') {
  my $out = { board => $board->{shortUrl}, milestones => [ map { { id => $_->{id}, name => $_->{name}, exit => $_->{exit} } } @MS ], epics => \@EP,
    stories => [ map { my $s = $_; +{ (map { $_ => $s->{$_} } qw(id epic ms size status deps screen t g url)), ac => [ map { $_->{text} } @{$s->{ac}} ], ticked => [ map { $_->{done} } @{$s->{ac}} ] } } @S ] };
  binmode(STDOUT, ':raw'); print JSON::PP->new->utf8->canonical->pretty->encode($out);
}
else { die "unknown command $cmd. Use summary, check, show, find or json.\n"; }
