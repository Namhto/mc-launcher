# Scans and the pills in the README

The pills under the title of `README.md` show test coverage and known vulnerabilities. There is no CI service, so they are measured by hand: `perl tools/scan-pills.pl` measures, draws the pictures in `docs/images/pills/` and writes the pills, the day and the commit into the README. It belongs to "Closing a milestone" in `workflow.md`, and may run at any other time on a `chore/` branch. Between two runs the pills say what was true on the day they name.

The pictures are files of this repository, so that neither reading nor writing the README depends on another service.

| Pill | Measured by | What it says |
|---|---|---|
| Rust line coverage | `cargo llvm-cov` | Lines of the core, the command line and the app that the Rust tests run. The unit tests inside those files and the test server are left out, because they always run. |
| UI line coverage | Vitest with its Istanbul provider | Lines of `src/` that the UI tests run. A file without any test counts as not covered. The V8 provider was not taken: in version 5.1.2 it counted no lines at all for such a file here. |
| cargo audit, npm audit | `cargo audit`, `npm audit` | Known vulnerabilities in the crates and the npm packages, development packages included |
| Sonar coverage | A local SonarQube, from the two reports above | Lines and conditions together, by Sonar's own formula |
| Sonar | A local SonarQube | What its rules find in our own code. These are not known vulnerabilities of packages. |

The script needs `cargo-audit`, `cargo-llvm-cov` and `rustup component add llvm-tools`. It writes nothing when a measurement fails, when there are uncommitted changes, or when the branch changes the code or its packages.

## With Sonar

At each milestone a server is set up as below in a folder for temporary files, and the folder is deleted after the measurement (user decision, 25 Dec 2026: the pills are kept up to date, and nothing of the scan stays on the computer). Without a server the two pills of Sonar are left out, so that no old value stays. With one, set `SONAR_HOST_URL` (only `http://127.0.0.1:<port>` is accepted, because the scan sends the source there) and `SONAR_TOKEN`, and have `sonar-scanner` on the PATH. The settings of the scan are in `sonar-project.properties`.

The set-up, with nothing installed. Compare each download with the hash that its publisher names:

1. `SONAR_USER_HOME` set to a folder inside the temporary one, because the scanner keeps its cache in the home folder otherwise.
2. JDK 21, SonarQube Community Build 26.12 and SonarScanner CLI 8.5, each as a ZIP file.
3. The [community Rust plugin](https://github.com/SonarQubeCommunity/sonar-rust/releases) in `extensions/plugins`. Since 26.11 the free edition reads no Rust without it, and Sonar no longer maintains it.
4. In `conf/sonar.properties`: `sonar.web.host=127.0.0.1`, `sonar.search.host=127.0.0.1`, `sonar.web.javaAdditionalOpts=-Dh2.bindAddress=127.0.0.1`, `sonar.telemetry.enable=false`, `sonar.updatecenter.activate=false`.
5. Start it with `java -jar lib/sonar-application-<version>.jar`, change the password of `admin`, and make a token. Stop the server when the script has ended.

## No Wiz

The Wiz CLI runs on Windows, but a scan has to sign in to a Wiz account, which is a paid product with a trial on request. There is none, so there is no pill of Wiz. The two audits answer the same question for the packages: which of them have a known vulnerability.
