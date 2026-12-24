# Rules of the local check that tools/test.sh tests on their own. Sourced, not run.

# A reviewer file has a name, a description and one model line, which says fable (user decision).
# Any second line that a YAML reader could take for a model key counts, however it is written.
reviewer_file_ok() {
  perl -0777 -ne '
    my ($fm) = /\A---\r?\n(.*?)^---\s*$/ms;
    my @models = defined $fm ? $fm =~ /^\s*["\x27]?model["\x27]?\s*:/mig : ();
    $ok = 1 if @models == 1 && $fm =~ /^name: \S/m && $fm =~ /^description: \S/m && $fm =~ /^model: fable\s*$/m;
    END { exit($ok ? 0 : 1) }' < "$1"
}

# True when the installed packages may not match package.json and its lock file. npm writes the inner lock file
# whenever it installs. npm ci then also fails when package.json asks for something the lock file does not hold.
packages_outdated() {
  local installed=node_modules/.package-lock.json
  [ ! -f "$installed" ] || [ package-lock.json -nt "$installed" ] || [ package.json -nt "$installed" ]
}
