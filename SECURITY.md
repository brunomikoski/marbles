# Security

## Reporting a vulnerability

Report it privately: on the repository's Security tab, choose "Report a vulnerability" ([direct link](https://github.com/brunomikoski/marbles/security/advisories/new)). Please do not open a public issue or pull request for it. Say what you found, how to reproduce it and which version of Marbles you ran.

## What counts

- The local inbox on `127.0.0.1` and the `marbles-cli` tool: anything that lets a web page, another user or another PC reach it, or lets a caller do more than `GUIDELINES.md` says.
- The updater and the installer, including `install.ps1`: anything that lets someone else's code run, or an update be swapped.
- The refresh scripts the dock runs for a marble package.
- The website at marbles.bar.

## Supported versions

Only the newest release gets fixes. Update first and check that the problem is still there.
