# Security Policy

Probe is an AMR fleet control and orchestration system. A defect in it can move
machines. We would rather hear about a problem early and awkwardly than late and
politely.

## Reporting a vulnerability

Report it privately through GitHub: open the **Security** tab of this repository
and choose **Report a vulnerability**. The report is visible only to you and the
maintainer, and we can talk it through there and publish an advisory when a fix
ships. This is the only reporting channel; please do not open a public issue or
discuss the details in a public channel elsewhere.

Helpful things to include, to whatever extent you have them:

- what an attacker gains, and what access they need to start
- affected component (Solution server, Fleet server, robot adapter, web client,
  or a dependency) and version or commit
- reproduction steps, or a proof of concept
- whether you believe it is already being exploited

You do not need a complete analysis to file. A vague report of something real is
worth more than silence.

## What happens next

| Stage | Target |
|---|---|
| We acknowledge the report | 5 business days |
| We tell you our initial assessment — affected or not, and severity | 10 business days |
| We agree a remediation timeline with you | with the assessment |

If a report turns out not to affect Probe, we will say so and explain why. That
explanation is recorded on our side too, so the same advisory does not get
re-triaged from scratch every time it resurfaces.

We follow coordinated disclosure: we ask that you give us time to ship a fix
before publishing, and we will credit you when we do unless you prefer otherwise.
We will not pursue legal action against good-faith research that respects user
privacy, avoids service disruption, and does not access data beyond what is
needed to demonstrate the issue.

## Scope

In scope: the Probe servers, the web client, the robot-side adapters, and our
handling of third-party dependencies shipped inside those artifacts.

Out of scope: deployments you control (network segmentation, credential
management, and operating-system hardening on site), and findings in third-party
software that we neither ship nor configure. If a dependency we ship is
vulnerable, that is in scope — tell us.

## Supported versions

**Probe 0.1.0 is a pre-release.** There is no supported release line, and no
version of Probe should be treated as production-ready today. Reports are handled
against the latest `develop`.

A published support period — how long a given release receives security updates —
is a product commitment that has not been made yet. It will appear here before
the first release meant for production use.

## Software Bill of Materials

We generate CycloneDX SBOMs for every shipped artifact. They are produced by
`deploy/generate-sbom.mjs` and published as build artifacts. If you need the SBOM
for a specific build, ask through the reporting channel above.

Note that an SBOM lists the resolved dependency graph, which is a superset of
what is actually compiled into a binary — some listed components are excluded by
feature flags and never built. We take that into account when assessing whether
an advisory affects us, and we will tell you which case applies to your report.

## Our own process

Internal handling — how we triage, what we record, and which regulatory
obligations we track — is documented in
`.cowork/04_implementation/vulnerability_management.md`.
