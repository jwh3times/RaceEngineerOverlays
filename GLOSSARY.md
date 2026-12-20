# Fennec Overlays

The language of sim-racing overlays: the information shown to a driver on top of the sim while
they race, and the sims it comes from.

## Language

### Brand

**Fennec Racing**:
The brand both of its products ship under, Fennec Overlays and Fennec Insights.
_Avoid_: Race Engineer Overlays, ApexRacers (the products' former names)

**Fennec Overlays**:
The product this glossary describes: the overlay a driver runs on Windows while racing.
_Avoid_: Race Engineer Overlays (its former name)

**Fennec Insights**:
The other Fennec Racing product: a web app comparing a driver's weekly lap times with the whole
field's.
_Avoid_: ApexRacers (its former name)

**reo**:
Fennec Overlays' codename inside its code: its crates and its developer CLI. A driver never sees
it.
_Avoid_: in anything a driver reads

### Sims and their data

**Sim**:
A racing simulator reo reads from, such as iRacing or Le Mans Ultimate.
_Avoid_: game, title

**Tape**:
A recording of a sim's telemetry and session data that can be replayed in place of the live sim.
_Avoid_: replay (iRacing's own replay is a different thing), log, dump

### Race timing

**Gap**:
The time a car is behind the leader of its own class. In practice and qualifying, how much slower
its best lap is than the fastest lap in its class.
_Avoid_: delta (that is the Delta widget's term), behind

**Interval**:
The time a car is behind the car directly ahead of it in its own class. In practice and
qualifying, how much slower its best lap is than that car's.
_Avoid_: gap (for the car ahead), split

**Stint**:
The laps a car has run since it last left pit road, or since the start if it has not pitted.

**Lap comparison**:
A car's most recent laps set one by one against the driver's own most recent laps, showing which
was faster.
_Avoid_: lap delta (delta is the Delta widget's term)

### Cars

**Driver**:
The person racing with reo, in their own car. Everyone else on track is another driver.
_Avoid_: player, user

**Manufacturer**:
The company that builds a car, shown by its emblem or a short abbreviation.
_Avoid_: make, marque, brand

**Emblem**:
A manufacturer's logo image.
_Avoid_: logo, badge, car brand

**Emblem pack**:
The set of emblems reo installs alongside the app, kept apart from its source code.

### Widgets

**Widget**:
One self-contained display of race information, such as the Relative or the Fuel widget, placed
on screen on its own.
_Avoid_: overlay (for one display), HUD element, panel

**Overlay**:
What reo is as a whole: the set of widgets drawn on top of the sim while racing.
_Avoid_: using it for a single widget

**Standings**:
The field in race order, or best-lap order in practice and qualifying, grouped by class in a
multiclass race. Each car has a row showing the columns the driver chooses, such as its
manufacturer, gap and interval, last and best lap, lap comparison, stint, tyre compound and
positions gained or lost since the start.
_Avoid_: leaderboard, timing tower

**Relative**:
The cars physically nearest the driver on track, ahead and behind, with the time to each and
whether they are lapping or being lapped.
_Avoid_: proximity list

**Track map**:
An outline of the track with every car's position on it, coloured by class.
_Avoid_: minimap

**Flat map**:
The lap drawn as a straight strip, with every car placed by its lap distance and coloured by
class. It needs no track outline.
_Avoid_: track ribbon, linear map

**Radar**:
A top-down view of the cars within a few car lengths of the driver.
_Avoid_: proximity radar

**Blind spot**:
A marker at the edge of the screen while a car is alongside the driver.
_Avoid_: spotter (the sim's spotter is a voice), radar

**Weather**:
Track and air temperature, track wetness, rain and wind, and whether conditions are changing.
_Avoid_: forecast (no sim gives reo one)

**Flag**:
The flag currently shown to the driver, displayed prominently.

**Inputs**:
Throttle, brake, clutch and steering as a trace and as bars, with gear and speed.
_Avoid_: pedals, telemetry (too broad)

**Delta**:
The driver's live time difference to a reference lap, shown as a bar.
_Avoid_: delta bar (as the term), lap delta

**Fuel**:
Fuel used per lap, laps of fuel remaining, and the fuel needed to finish.
_Avoid_: fuel calculator

**Pit strategy**:
The pit window, the number of stops, the estimated time lost in the pits and where the driver
rejoins. Fuel amounts belong to the Fuel widget.
_Avoid_: strategy (alone), pit calculator

**Race incidents**:
The driver's incident count against the session's limit, and a feed of incidents involving
other cars.
_Avoid_: incidents (alone), x-count

**Setup cover**:
A panel that hides the car setup screen from viewers of a stream.
_Avoid_: setup hider, privacy screen

### Configuration

**Edit mode**:
The state in which the driver moves, resizes and shows or hides widgets on screen, instead of
racing with them.
_Avoid_: layout mode, settings

**Layout**:
Where each widget sits and how large it is, saved as a whole.

**Theme**:
The look applied to every widget: colours, fonts and shapes.
_Avoid_: skin, style

**Profile**:
The layout and theme used for one sim.
_Avoid_: preset

### Performance

**Performance budget**:
The firm limits on what reo may cost the sim and the machine while racing: the sim's frame time,
CPU, memory, frames never shown and process priority. A release that breaks one isn't promoted
unless the breach is waived in its release notes.
_Avoid_: target (for a firm limit), perf goals

**Reference workload**:
What the performance budget is measured on: every widget, one of each, placed as the driver races,
in a live race with natural traffic.
_Avoid_: benchmark, test load

**Baseline**:
The sim measured with reo not running, in the same session as the run it is compared with.
_Avoid_: control, idle run

**Fast widget**:
A widget that redraws at the sim's rate instead of only when its data changes: Inputs, Delta,
Radar and Track map.
_Avoid_: live widget, realtime widget

### Releases

**Promoted release**:
A release the maintainer marks as full, so the updater offers it to users.
_Avoid_: stable, production

**Alpha**:
reo's first public stage, unsigned, which ends once a driver can install, update and race with
Relative and Standings.
_Avoid_: preview, early access

**Beta**:
The unsigned public stage after alpha, which adds the remaining widgets in order up to 1.0.
_Avoid_: release candidate, early access
