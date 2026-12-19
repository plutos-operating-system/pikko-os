# Step two of the blue look: the white apps and the full launchpad

Date: 2026-12-18. Status: started on Arun's yes (18 Dec, 13:02 Dubai time).
Drawings: the design canvas's "Apps and wallpaper" page, boards "Launchpad"
(LaunchAll, LaunchFind, LaunchSide) and "Every app, with a preview" (one Pv
board per app). Step one (#105) made the desktop blue; apps stayed dark.

## What step two changes

- Every built-in app that has a drawing becomes a white window: a white page,
  ink text, grey second text, blue for the one main action. The title bar is
  already white (app-host/src/top.rs).
- The Apps grid becomes the full launchpad: every app over the wallpaper, and
  typing finds one.
- Plutos for phone is in step two too, but its code is not in this
  repository, so it is not part of this work.

## What stays

- The Terminal stays dark inside (its board draws a #0E1116 page). Camera's
  picture stays dark; its controls go white.
- Old slides, sheets, documents and charts look the same (step one's rule).
- Clock is changing in its own work (clock-window, clock-assistant) and is
  left to it. Browser is its own work (plutos-browser). News is step three.
- Settings' accent tiles keep their colours.

## Shared rules (every white app)

| Role | Token | Value |
| --- | --- | --- |
| Page | --page | #FFFFFF |
| Text | --ink | #12151C |
| Second text, icons at rest | --quiet | #666D7C |
| Side bars, keys, fields | --soft-fill | #F5F6F8 |
| Lines between parts | --hairline | #E8EAEF |
| A chosen row, place or tab | --chosen-fill (new) | #E7EEFC |
| The one main action, chosen icons | --brand, white text | #1F4FC4 |

- An app opts in with `startApp(body, { look: "light" })`; the frame then
  draws the page white, the text ink and the focus ring blue. An app that has
  not moved yet stays dark, so nothing is half done.
- On a chosen row, second text is --ink, not --quiet: --quiet on
  --chosen-fill is 4.46:1, under the 4.5:1 every text pair must reach.
- Rows are 38 to 42 px with 8 to 10 px corners; side bars are about 170 px
  with a hairline on their inner edge; section labels are 12.5 to 13 px quiet
  text.
- "Working" and "needs you" stay dots beside words on light (tokens.css).
- High contrast (hc.css) and reduced motion keep working: quiet text deepens
  to 7:1 and lines turn ink.
- Each app's pictures (tests/goldens) are drawn again on GitHub's
  ubuntu-24.04 runner with desktop/docker/ui-run.sh (Remote test).

## Each app, from its drawing

- **Calculator** (PvCalculator): a white window; keys on --soft-fill with
  12 px corners; digits ink, operators and C ± % in --brand at 600; "=" a
  --brand key with white text. The sum above the answer is --quiet; the
  answer is large Inter Display at 600.
- **Files** (PvFiles): places on the left (170 px, hairline edge); the chosen
  place on --chosen-fill with a blue icon and 600 text; folder icons blue,
  file icons quiet; size and date columns quiet at 13 px; the chosen file row
  on --chosen-fill.
- **Settings** (PvSettings): search field on --soft-fill; groups (Assistant,
  Connections, This computer, You) as quiet labels; the chosen page on
  --chosen-fill; switches blue when on, #8A91A0 when off; wallpaper choices
  as pictures with their names.
- **Notes** (PvNotes): the list of notes on the left with the chosen one on
  --chosen-fill; the note on white; checklist ticks in --brand.
- **Office** (PvOffice, also Docs, Sheets and Slides inside it): a white tool
  bar with Heading, B, I, U; Export as a quiet button, "Ask Plutos" and Save
  with Save the one blue button; the page white on a --soft-fill desk; the
  status line (Saved 9:40, 214 words) quiet. Document content keeps its own
  colours.
- **Viewer** (PvViewer): a white page on --soft-fill, ink text.
- **Photos** (PvPhotos): a white window, month headings in ink, pictures in a
  grid.
- **Camera** (PvCamera): the picture dark (#0E1116); Photo / Video as a
  white switch below it; the shutter blue.
- **Music** (PvMusic): the playlist heading with its count quiet; the playing
  song on --chosen-fill; play controls in --brand.
- **App store** (PvAppStore): an app's page white; Install the blue button;
  what it can do as rows with their answers quiet; where to get it as rows.

## The launchpad, from its drawings

- **Every app, over your wallpaper** (LaunchAll): the wallpaper stays in view
  under a navy tint, rgba(9, 20, 55, 0.38). The heading "Apps" (34 px, 600,
  white), a white search pill, 420 by 48 px, "Find an app", and "Get more
  apps" as a white link. Sections "Built in", "Made by you" and "From the
  web", each a white 15 px heading; built-in apps seven to a row; each app a
  large icon with a soft shadow and its name in white at 600. The dock stays
  in view below.
- **Type to find one** (LaunchFind): typing filters the apps as you type
  ("ca": Calculator, Camera) and says how many it found and what Return opens:
  "2 apps. Press Return to open Calculator."
- **Or slide it in from the side, over your work** (LaunchSide): a white
  panel, 290 px, at the left over the windows: "Find an app", then the apps
  in groups (Work: Files, Office, Notes, Viewer. Pictures and music: Photos,
  Camera, Music. Internet: Browser, News. Tools: Calculator, Terminal, App
  store, Settings), and "All apps" and "Get more" at its foot. This needs a
  new way to open it and is built after the grid.
- Each "with a preview" board also draws a card under the app: its name, one
  line on what it does ("Do sums and convert units"), an "In the dock"
  switch and Open. Those lines are new words; they come with the side panel.

## Order

1. The shared frame and --chosen-fill (this change).
2. Side by side, each on its own branch from 1: Calculator, Files, Settings,
   the launchpad grid with type-to-find.
3. Then Notes, Office, Viewer, Photos, Camera, Music, App store.
4. Then the side panel and its cards.

Nothing merges without Arun's yes.
