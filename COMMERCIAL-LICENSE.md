# Commercial License

Probe is released under the **GNU Affero General Public License v3.0 or later**
(see [LICENSE](LICENSE)). A **commercial license** is available as an alternative
for parties who cannot or do not wish to meet the AGPL's obligations.

Copyright holder: **LIM SEUNG HYUN**

---

## Which one do you need?

Both options permit commercial use. They differ only in what you owe in return.

| | AGPL-3.0-or-later | Commercial license |
|---|---|---|
| Cost | Free | Negotiated |
| Commercial use | ✅ Permitted | ✅ Permitted |
| Modify the source | ✅ Permitted | ✅ Permitted |
| **Must publish your source** | ✅ Required | ❌ Waived |
| Applies when you… | distribute the software, **or run a modified version that users reach over a network** (§13) | — |

**The AGPL does not require anyone's permission to use Probe commercially.**
What the commercial license sells is the **waiver of the source-disclosure
obligation**, not permission to use the software.

## The clause that usually decides it — §13

Under the plain GPL, copyleft is triggered by *distribution*. A company that
runs the software on its own servers and sells access to it distributes nothing,
and therefore owes nothing.

**AGPL §13 closes that gap.** If you run a modified version of Probe and users
interact with it over a network, those users must be offered the Corresponding
Source of your version. Fleet control is commonly delivered as a hosted service,
so this is the clause that most often makes the commercial license the practical
choice.

## You likely need a commercial license if

- You ship Probe inside a **proprietary product** and cannot release that
  product's source.
- You operate a **hosted / SaaS fleet-control service** built on a modified
  Probe and cannot publish your modifications.
- You have integrated Probe with **site-specific adapters or plugins** that you
  are contractually barred from disclosing (system integrators: this is the
  common case — see the note on plugin boundaries below).
- Your legal or procurement policy prohibits AGPL components outright.

## You do **not** need one if

- You use Probe **internally, unmodified**, and no external users reach it over
  a network.
- You are willing to publish your modifications under the AGPL.
- You are evaluating, researching, or building a proof of concept.

## Plugin and adapter boundaries

Probe is built on a plugin/port architecture. **Where a plugin sits determines
whether the AGPL reaches it**, and that question is decided by how it is
integrated rather than by what it is called:

- A plugin compiled and linked into a Probe binary is a derivative work.
- A component in a separate process that communicates only over a documented
  network protocol (gRPC / MQTT) is a far weaker case for derivation.

If you are unsure which side your integration falls on, ask before you build —
the answer is much cheaper to act on at design time than after delivery.

## How to inquire

Contact the copyright holder: **lim8603@gmail.com**

To get a useful first answer, include:

1. Your organization and the product or service Probe would sit inside.
2. Deployment shape — on-premise, hosted for your own use, or offered to
   third parties.
3. Scale — sites, robots, or seats.
4. Which Probe components you intend to modify, and whether you intend to
   distribute those modifications.
5. Whether you need site-specific plugins or adapters to stay closed.

---

*This document describes the licensing options. It is not itself a license and
grants no rights. A commercial license takes effect only through a signed
agreement with the copyright holder.*
