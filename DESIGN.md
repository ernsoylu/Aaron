---
name: Aaron Workbench
description: A light, compact model-based design workbench that reads like a precise engineering drawing.
colors:
  drafting-blue: "#1971c2"
  drafting-blue-deep: "#1864ab"
  drafting-blue-wash: "rgba(25, 113, 194, 0.1)"
  sheet-white: "#ffffff"
  margin-grey: "#f8f9fa"
  title-block-grey: "#f1f3f5"
  rule-line: "#dee2e6"
  input-stroke: "#ced4da"
  ink: "#000000"
  annotation-grey: "#5c636a"
  placeholder-grey: "#6f767e"
  verdict-pass: "#237a36"
  verdict-fail: "#c92a2a"
  caution-rust: "#b8420a"
  search-amber: "#fcc419"
  requirement-violet: "#6741d9"
  signal-bool: "#74c0fc"
  signal-i8: "#c0eb75"
  signal-i16: "#a9e34b"
  signal-i32: "#82c91e"
  signal-i64: "#5c940d"
  signal-u8: "#ffa94d"
  signal-u16: "#ff922b"
  signal-u32: "#f76707"
  signal-u64: "#d9480f"
  signal-f32: "#da77f2"
  signal-f64: "#ae3ec9"
typography:
  title:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif"
    fontSize: "14px"
    fontWeight: 700
    lineHeight: 1.45
  body:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.55
  body-sm:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.55
  label:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif"
    fontSize: "12px"
    fontWeight: 500
    lineHeight: 1.55
  label-caps:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif"
    fontSize: "12px"
    fontWeight: 700
    lineHeight: 1.55
  node-title:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif"
    fontSize: "12px"
    fontWeight: 700
    lineHeight: 1.55
  node-meta:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif"
    fontSize: "11px"
    fontWeight: 400
    lineHeight: 1.55
  mono:
    fontFamily: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, Liberation Mono, Courier New, monospace"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.55
rounded:
  sm: "4px"
  node: "6px"
  pill: "1000px"
spacing:
  hair: "2px"
  tight: "4px"
  gap: "6px"
  xs: "10px"
  md: "16px"
components:
  button-primary:
    backgroundColor: "{colors.drafting-blue}"
    textColor: "{colors.sheet-white}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "0 14px"
    height: "30px"
  button-primary-hover:
    backgroundColor: "{colors.drafting-blue-deep}"
  button-light:
    backgroundColor: "{colors.drafting-blue-wash}"
    textColor: "{colors.drafting-blue-deep}"
    rounded: "{rounded.sm}"
    padding: "0 8px"
    height: "26px"
  button-subtle:
    textColor: "{colors.ink}"
    rounded: "{rounded.sm}"
    padding: "0 8px"
    height: "26px"
  input:
    backgroundColor: "{colors.sheet-white}"
    textColor: "{colors.ink}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.sm}"
    padding: "0 10px"
    height: "30px"
  tab:
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    padding: "10px 16px"
    height: "36px"
  dock-header:
    backgroundColor: "{colors.title-block-grey}"
    textColor: "{colors.annotation-grey}"
    typography: "{typography.label-caps}"
    padding: "2px 10px"
  dock-panel:
    backgroundColor: "{colors.margin-grey}"
    padding: "10px"
  block-node:
    backgroundColor: "{colors.sheet-white}"
    textColor: "{colors.ink}"
    typography: "{typography.node-meta}"
    rounded: "{rounded.node}"
    padding: "6px 10px"
  badge-pass:
    backgroundColor: "{colors.verdict-pass}"
    textColor: "{colors.sheet-white}"
    rounded: "{rounded.pill}"
  badge-fail:
    backgroundColor: "{colors.verdict-fail}"
    textColor: "{colors.sheet-white}"
    rounded: "{rounded.pill}"
---

# Design System: Aaron Workbench

## Overview

**Creative North Star: "The Engineering Drawing"**

Aaron reads like a well-kept technical drawing sheet. The work, the block diagram, sits on a white field; everything around it is margin and title block: quiet greys, fine rules, and small precise labels. Hierarchy comes from annotation (weight, size, position and a thin rule) rather than from fills, shadows or colour. The eye should land on the diagram, then on the one thing that is selected or wrong.

The system is compact and exact. Controls are small (26–30px tall), corners are tight, borders are hairlines and nothing floats at rest. It is built on Mantine's primitives and follows the conventions of established model-based-design tools so engineers feel at home, while keeping its own identity. Density is a feature: an engineer should see the model, its properties and its diagnostics at once.

Colour is a measurement, not a mood. Hue appears only where it carries information: the type of a signal, a verdict, a selection or focus, a requirement link, a search hit. A screen with no errors and nothing selected is almost entirely ink on paper.

**Key Characteristics:**
- Light, flat, white working field framed by grey chrome.
- Compact controls (26–30px), 4px corners, 1px rules, no resting shadows.
- The platform's own system UI face; monospace only for code, JSON and data.
- Hue reserved for signal types, verdicts, selection/focus and links.
- Every text and status colour meets WCAG AA; nothing functional below 11px.

## Colors

A drafting palette: white sheet, grey margins and rules, black ink, one blue for selection and action, and a strict set of status and signal hues.

### Primary
- **Drafting Blue** ({colors.drafting-blue}): the primary action (Apply, Generate C, Create), the selected block outline, the active document tab underline, focus rings and the active compact-panel tab. The deep variant ({colors.drafting-blue-deep}) is its hover and the text of light (washed) buttons such as the ribbon's block categories; the wash ({colors.drafting-blue-wash}) is their fill and the selected row in tables.

### Neutral
- **Sheet White**: the diagram canvas, block bodies, inputs, document panels.
- **Margin Grey**: the side docks (Explorer, Properties) and compact drawers.
- **Title-Block Grey**: menu bar and ribbon chrome, dock headers, collapsed-panel rails.
- **Rule Line**: every structural border and divider (dock edges, panel separators, table rules).
- **Input Stroke**: input borders and the resting outline of a block.
- **Ink**: all body text, titles and labels.
- **Annotation Grey**: secondary text (Mantine `dimmed`): hints, metadata lines, dock-header captions, empty states. Tuned to 5.4:1 on title-block grey, still one visible step below ink.
- **Placeholder Grey**: input placeholders (4.6:1 on white).

### Status
- **Verdict Pass**, **Verdict Fail**, **Caution Rust**: pass/verified, fail/error/invalid, and warning/missing/pause. They replace Mantine's stock green, red and orange through the theme (`--mantine-color-{hue}-filled`, `-text`, `-light-color`), so `color="green"` anywhere in the app is already AA-safe as text and under white text.
- **Search Amber**: the two-second outline on a block found by search or picked from Diagnostics. Outline only, never text.
- **Requirement Violet**: the "R" badge on a block that implements a requirement.

### Signal Type Key
The eleven `signal-*` colours fill port handles by scalar type: blue for `bool`; lime from light to dark for `i8`→`i64`; orange for `u8`→`u64`; grape for `f32`/`f64`. Darker means wider. They are always paired with a text cue (port title, type select, `[type cue]` line), never the only carrier of type.

### Named Rules
**The Signal-Only Hue Rule.** Hue is allowed only for signal type, verdict/status, selection and focus, requirement links and search highlight. No decorative colour, no colour-coded sections, no tinted panels for atmosphere.

**The Token-Only Rule.** Components reference Mantine variables (`var(--mantine-color-…)`) or theme colour names, never hex. New hues are added to the theme in `apps/web/src/main.tsx`, checked to 4.5:1, then used.

## Typography

**Body Font:** the platform's system UI stack (-apple-system, Segoe UI, Roboto, …)
**Mono Font:** ui-monospace / SFMono-Regular / Menlo / Consolas stack

**Character:** native and unremarkable on purpose: the type should feel like the operating system's own instrument panel, letting numbers and names carry the meaning.

### Hierarchy
- **Title** (700, 14px, 1.45): panel titles: the selected block's name in Properties, the project name in Explorer, document headers.
- **Body** (400, 14px, 1.55): menu-bar entries, ribbon tabs, document tabs.
- **Body small** (400, 12px, 1.55): the default for panel content, table cells, inputs, hints and diagnostics.
- **Label** (500, 12px): form field labels; 600 on compact buttons.
- **Label caps** (700, 12px, uppercase, annotation grey): dock headers ("EXPLORER", "PROPERTIES").
- **Node title** (700, 12px) and **node meta** (400, 11px): the block's name, its kind and its italic type cue inside the diagram.
- **Mono** (12px): C preview, the JSON escape hatch, never for labels or decoration.

### Named Rules
**The 11px Floor Rule.** No functional text, including type selects, badges, cues, attribution and table cells, renders below 11px.

**The Numbers Line Up Rule.** Tables, tick counters and the zoom readout use tabular numerals.

## Layout

A fixed desktop workbench: a 112px top bar (30px menu row plus ribbon tabs and one row of controls), a left Explorer dock (20% by default), a right Properties dock (22%), and tabbed documents in the centre. Docks are resizable (8–80%) and collapse to a 26px labelled rail; sizes, visibility and the open tabs persist per project. Below 900px the docks become slide-over drawers (85% wide) switched by a bottom tab bar labelled Explorer / Editor / Properties.

Spacing is tight and rhythmic: 4–6px inside groups, 10px panel padding, 16px between distinct regions. Lists and tables use 1–2px vertical cell padding; density over air.

### Named Rules
**The Sheet and Margin Rule.** The thing being edited sits on white; the chrome that frames it is grey. A new panel or document follows the same split.

## Elevation & Depth

Flat. Surfaces are separated by 1px rule lines and the white/grey tonal step, never by resting shadows. Shadows appear only on layers that genuinely float above the work: dropdown menus, popovers, the block-search results and compact-mode drawers.

### Named Rules
**The Flat Sheet Rule.** If it does not float over other content, it has no shadow.

## Shapes

Tight, consistent geometry: 4px corners on every control, menu and input; 6px on diagram blocks so they read as objects on the sheet; fully rounded pills only for status badges. Borders are 1px, except the 2px block outline that carries state (rest, selected, error, search hit).

## Components

### Buttons
Compact and exact.
- **Shape:** gently squared (4px).
- **Primary:** drafting blue with white label, 30px tall: one per area (Apply, Generate C, Create).
- **Light:** blue wash with deep-blue text, 26px: the ribbon's block-category dropdowns and secondary actions.
- **Subtle / Default:** transparent or white with ink text: menu bar (File, Add to Project), explorer entries, canvas controls.
- **Hover / Focus:** hover deepens the fill one step; keyboard focus shows Mantine's blue focus ring. No movement, no glow.

### Inputs / Fields
- **Style:** white, 1px input-stroke border, 4px corners, 30px tall, 12px text, label above in 12px/500.
- **Focus:** drafting-blue border.
- **Error:** fail-red border with a short message naming the problem and the fix ("Lower limit: enter a finite number").

### Navigation
- **Menu bar:** subtle buttons on title-block grey.
- **Ribbon:** outline tabs (Modeling, C Code, View) over one row of compact controls.
- **Document tabs:** kind glyph plus file name, close on × or the Delete key; C Preview pinned right.
- **Docks:** label-caps header with a hide chevron; collapsed docks leave a vertical labelled rail.

### Block Node (signature)
The diagram's unit: a white 6px-cornered card, 120–180px wide, 2px outline whose colour is its state (input stroke at rest, drafting blue selected, fail red with an error, search amber when found). Inside: the name (node title), the kind when it differs from the name, an italic type cue, and the type select. Input handles sit on the left and outputs on the right, coloured by the Signal Type Key and titled with name and type. A violet "R" badge marks a linked requirement.

### Tables
Mantine tables with borders, sticky headers and 12px cells; the selected row takes the blue wash, failing ticks a red wash, missing traceability an orange wash. Clickable rows are focusable and open with Enter or Space. Tick tables use fixed 26px rows so cases longer than 200 ticks can render only the rows in view; keep any new per-tick table on that fixed height.

### Undo Line
Destructive edits in document editors (deleting a case, requirement or dictionary entry) happen immediately and offer a one-line "Deleted … Undo" status under the editor header for 10 seconds, instead of a confirmation dialog.

### Status Badges
Filled pills in the status colours with white text (pass, fail, not run in grey), used for verdicts and requirement implementation/verification state.

## Do's and Don'ts

### Do:
- **Do** keep the canvas and documents white and the chrome grey (The Sheet and Margin Rule).
- **Do** use the theme's status colours (`green`, `red`, `orange`) for verdicts and diagnostics: they are pre-tuned to AA.
- **Do** pair every colour cue with text: type names on ports, ✓/✗ glyphs with verdict colours.
- **Do** keep controls compact: 26px for toolbar buttons, 30px for inputs and primary actions, 4px corners.
- **Do** honour reduced motion: dock slides drop to 0ms; keep transitions at 150ms or less otherwise.

### Don't:
- **Don't** make the workbench dark by default; a dark theme may only ever be an opt-in.
- **Don't** use colour decoratively: no tinted sections, accent stripes or colour-coded panels (The Signal-Only Hue Rule).
- **Don't** bring marketing styling into the workbench: no gradients, glass, oversized type, hero illustrations or card grids.
- **Don't** hard-code hex values in components (The Token-Only Rule).
- **Don't** render functional text below 11px (The 11px Floor Rule).
- **Don't** add resting shadows to panels, blocks or cards (The Flat Sheet Rule).
