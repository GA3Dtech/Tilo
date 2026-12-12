# Security policy

Tilo is a prototype heading for a public beta. We take reports seriously and thank everyone who
helps keep its users safe.

## Reporting a vulnerability

Please **do not open a public issue** for a security problem. Use GitHub's private reporting
instead: on the repository page, **Security → Report a vulnerability**. Only the maintainers see
the report.

Include what you can: the affected part (`noyau`, `noeud`, the app, the demo), steps or a test that
shows the problem, and what an attacker gains. A failing test in `noyau` or `simulation` is the
best report.

We aim to acknowledge within a week, and to agree with you on a disclosure date once a fix is
ready. There is no bug bounty.

## Scope and threat model

What Tilo protects, against whom, and what is known not to be protected yet: see
[docs/THREAT_MODEL.md](docs/THREAT_MODEL.md). Known limitations are also listed in the
[README](README.md#known-limitations).

Out of scope: attacks needing a fully compromised phone (root, malware), denial of service on the
public Iroh relays, and social engineering of the project's maintainers.
