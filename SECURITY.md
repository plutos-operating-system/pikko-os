# Security

Plutos OS lets an AI control a computer, so security problems matter more than usual. That includes ways to make the AI act without the user's OK, for example through instructions hidden in a web page, file or email.

## Reporting a problem

**Please don't open a public issue for a security problem.** Report it privately with the [Report a vulnerability](https://github.com/plutos-operating-system/plutos-os/security/advisories/new) button on this repository's Security tab.

It helps to include:

- what an attacker can do, and what they need first (a web page the user opens, a file they download, local access)
- the steps to make it happen, or a small proof of concept
- the version, from `pikko updates status`, and where you ran it (Ubuntu 26.04, the Mac app, a VM)

We will acknowledge your report within 7 days and keep you updated while we work on a fix. Please give us a chance to ship it before you publish the details.

## Supported versions

Plutos OS is before 1.0. Only the latest release gets security fixes, and it updates itself by default.

## In scope

- The assistant (`agentd`), the `pikko` command and the desktop in this repository
- The Plutos Agent Protocol and its permission checks
- The packages and the apt repository that ship them

Problems in Ubuntu's own packages belong with [Ubuntu's security team](https://ubuntu.com/security/disclosure-policy).
