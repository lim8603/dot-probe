# VDA 5050 adapter

Lets robots that speak VDA 5050 3.0.1 work in a Probe fleet beside robots on
Conduit, Probe's own protocol. They connect to the MQTT broker inside the fleet
server, on `/tenants/{robot id}/vda5050/{topic}`, each with a certificate of its
own. It has run against simulated robots (`vda-robot`) only so far.

| Item | VDA 5050 | Probe's VDA 5050 adapter |
|---|---|---|
| Orders released piece by piece (base and horizon) | Yes | Yes |
| Curved edges (`trajectory`) | Yes | Yes, for a robot whose factsheet lists it |
| `pick`, `drop`, `startCharging`, `stopCharging` | Yes | Yes |
| `cancelOrder`, `startPause`, `stopPause`, `initializePosition` | Yes | Yes |
| State, errors, battery, safety state, connection, factsheet | Yes | Yes, shown and raised as alarms |
| Map check (the robot must have the fleet's map enabled) | Yes | Yes |
| Emergency stop from the fleet | No such command | Asks for a pause and raises an alarm (native conduit robots handle fleet e-stop directly) |
| Ports, chargers and doors where the robot exchanges signals with equipment | Not defined | Not assigned over VDA 5050 (supported on Probe's native conduit robots) |
| Zones (`zoneSet`, `responses`), corridors, map download, certificate update | Yes | Not yet |
| `visualization` | Yes | Not read |
| How often a robot sends its state | On events, at least every 30 s | Needs one within 10 s: a robot slower than that gets no work |
