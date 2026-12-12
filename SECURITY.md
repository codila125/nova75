# Security policy

## Reporting a vulnerability

Please **don't** open a public issue for security problems. Report them privately through
[GitHub's private vulnerability reporting](../../security/advisories/new) instead.

Include what you found, how to reproduce it, and the impact. You'll get a reply as soon as possible,
and a fix and advisory will be published once the issue is resolved.

## Scope

In scope: the `nova75` library and CLI, for example memory-safety or input-handling bugs, or
commands that could damage a keyboard when given unexpected input.

Out of scope: vulnerabilities in the keyboard's own firmware or in AULA's software (report those to
the manufacturer), and issues that need an attacker to already control your computer.

## Supported versions

Only the latest release on `main` receives fixes.
