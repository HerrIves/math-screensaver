# Math Screensaver requirements

## Owner decision of 2026-12-27: Legacy freeze

The Legacy version is fixed at commit `9d0084b81c607d8f8f366fa85e6fa3487bd26c74`: the original WebGL/Canvas source, the seven original formulas, the HTML preview, the former system hosts, the build, the checks and the history are kept as an archived reference and fallback. No new Legacy features are developed; its code and data do not change without a separate owner decision. Existing Legacy checks are not switched off. R66: by owner decision the archived browser code, former hosts, build, checks and historical instructions were moved to `legacy/`; only paths and links between files changed, not behavior. The seven canonical files in the root `collections/` stay shared by Legacy and Rust and frozen.

The active product is one native Rust engine and UI for **Windows, macOS and Linux** (all three platforms are equal), with separate system integration for each OS. The new macOS version is built on Rust, not on the former WebKit host. Linux remains an active target platform. Add new shapes only to `native/rust-prototype/collections/`; the seven original files in the root `collections/` stay frozen. The requirements for real launches, system locking, security, visual quality and the absence of confirmed resource regressions remain; a build and offscreen tests do not replace checks on the target OS. The [development rules](../AGENTS.md) are mandatory.

## Historical specification / original Legacy reference

The sections below are kept as the history of the product requirements and as a visual reference; mentions of specific Legacy technologies, interface and folders do not mean that Legacy development continues. Later approved Rust decisions take precedence.

### First scene: trefoil

A screensaver for Windows, macOS and Linux shows three-dimensional graphs of mathematical formulas. The first curve is closed.

    x(t) = sin(t) + 2 sin(2t)
    y(t) = cos(t) − 2 cos(2t)
    z(t) = −sin(3t)
    0 ≤ t ≤ 2π

- The scene fills the whole screen, including the space under the formula and the projections. The formula and the projections are on transparent layers above the scene, without opaque panels.
- In the center, on a black background, a glowing point moves along the knot and leaves a trail of thin golden threads. The camera flies smoothly around the knot. Near turns cover far ones.
- Show the formula and the parameter range compactly at the top left. The font size is about two thirds of the first variant with a formula.
- At the right, from top to bottom, place three thin projections XY, XZ and YZ on faint axes. Make them about 20% smaller than in the first variant with projections. Each one uses the matching pair of coordinates of the same curve.
- At the bottom left only a circle in the current color is visible. On a click the palette slides out to the right. The choice changes the colors of the scene. The variants from the sketch are gold, turquoise, light blue, violet and pink. The last variant is the garland: a green line with lights that smoothly change color and brightness in the main WebGL view and in the fallback Canvas 2D; the miniature projections keep the green line. The chosen color is kept between launches.

## Check
Each new turn is shifted smoothly relative to the previous one. The thickness and brightness of the central trail decrease smoothly from 100% at the current point to zero at the oldest part; the central trail consists of fading threads, and the point is muted and surrounded by a soft halo. The formula and the miniatures describe the base curve. Labels and projections do not cover the knot. A click on the palette button allows choosing a color without closing the scene.

## Open questions
How can mouse control be combined with leaving the screensaver on each platform? Which formulas should be added next? The Lorenz attractor was discussed.

## Switching views
By default the three-dimensional view is in the center. A click on XY, XZ or YZ brings the chosen projection to the center. A clickable isometric view appears in its cell. When another plane is chosen, the previous miniature returns to its place and the isometric view moves to the cell of the new plane. A click on the isometric view brings back the three-dimensional view. The color is kept.

The design reference is the frame sent by the author, with soft golden highlights, thin interwoven threads and a bright point with a trail of sparks. The old static drawing is used only to check the geometry.

## Camera of the central view
- The mouse wheel changes the scale; moving with the right button held turns the figure. The miniatures keep their original angles.
- The ◎ button above the palette, or G, cycles through the ordinary camera, tracking at maximum magnification, and a camera behind the moving point that looks along the trajectory. The third click returns to the ordinary camera and the previous scale. In tracking mode the point stays in the center while the scale, rotation or projection changes; automatic rotation stops, and the chosen angle is kept until it is changed by hand. Switching it on sets the maximum scale at once. The point moves along the trajectory with an even step along the curve length; at the ends of open curves the turnaround slows down smoothly. The camera behind the point changes direction continuously, without a sudden change of the vertical axis. The camera behind the point uses the three-dimensional view; choosing a plane ends this mode.
- F hides all interface elements (formulas, projections, palette, buttons and an open editor) and leaves the animated central figure on the full screen. F again restores the former interface and keeps the color, projection, camera mode and editor state. F and G do nothing while text is being entered; Esc ends the screensaver in this mode too.
- In the mockup a double click restores the original angle and scale. Changing the view resets the rotation.

## Target platforms
Windows, macOS and Linux are equal. All three systems need the same scenes, formulas, projections, palette and camera control. The archived browser mockup demonstrates the reference interaction; the active implementation of these requirements is the shared native Rust engine. A finished version needs integration with each system.

Windows: in a full-screen launch with `/s` or without arguments, show the screensaver only on the largest monitor. If correct physical EDID sizes are unambiguously available for all connected screens, choose the largest diagonal; otherwise choose the largest number of pixels. On a tie, choose the primary monitor. The `/c` settings and the embedded `/p` preview keep their usual placement. Do not change other monitors, desktop settings or the system lock.

| Check before release | Windows | macOS | Linux |
|---|---|---|---|
| Installing and choosing the screensaver | Not verified | Not verified | Not verified |
| Starting when idle and leaving with the system lock kept | Not verified | Not verified | Not verified |
| Projections, palette, scale, rotation and tracking | Not verified | Not verified | Not verified |

Clarify the minimum OS versions and the supported Linux desktop environments. Check which mouse actions are available in system mode and in the interactive view.

## Leaving
On Windows, macOS and Linux one press of Esc ends the screensaver from any view, including tracking and an open palette. The system lock is kept.

## Engine and power use
The main scene needs a full 3D engine. The priority is the lowest load on the processor, graphics card and memory. WebGL 2 was proposed for the browser prototype. Still to do: load the geometry once, reuse buffers, and stop rendering in a hidden window. Compare resource use at rest, while tracking and while rotating on all target systems. In version 8 the main scene uses WebGL 2, and the miniatures and the fallback mode use Canvas 2D.

## Release specification
The scene flies smoothly around the knot in the three-dimensional mode. In the flat views the camera keeps the chosen projection until it is turned by hand. Black background, thin threads with brightness that varies with depth and highlights in the foreground. The formula matches the base curve; the shifts of the trail are a visual effect. Check a frame next to the author's sample, including the sizes of the side elements, whether the interweaving can be made out, and that the head is not overexposed.

## User formulas
A small collection button in the upper part of the scene is visible on the transparent background and opens the same editor by click or from the keyboard. A click on the formula opens the collection and the editor in all interactive modes, including the full-screen launch and the Windows preview, if the system shell passes input on. The system lock and authentication stay unchanged. Any user can name a curve, set three expressions of t and an interval, see a preview, save, choose the formula and propose it to the shared Git repository. Show the content before it is sent. There is no automatic publication. Pass on only the data of the mathematical expressions; exclude arbitrary code. Apply the same validation rules in the editor and when accepting contributions. On an error keep the previous scene. Changing the formula updates the projections and keeps the palette and the tracking.

The proposed process is one JSON file per formula and a review of changes through a pull request. The collection is in the collections folder of the shared project repository. The project address, automatic switching and the content of the built-in gallery are not agreed yet.

## Release conditions
Hand over the Git history, the instructions for building, installing and removing, packages for each OS, and a report with the actual configuration of the test machines. Check the behavior when idle, locked, waking up, and leaving with Esc. Measure load and memory on identical scenes at different resolutions, and state separately where measurement data is missing. Do not treat the browser mockup as proof that the system packages are ready.

## Voluntary support
Donate via PayPal is in the editor under Save locally. The button is active only when the owner's link is set explicitly in `legacy/donation-url.txt` (`donation-url.txt` in the installed package); an empty setting disables it. A click opens the exact HTTPS link in the browser (on Windows, the system browser), without an automatic payment or a jump to an unknown account. The system lock does not change.

## Editor and scaling of the collection
The interface is in English. The name is edited in Name. Search by name, two columns and vertical scrolling inside the gallery keep room for the editor. The personal collection is stored locally. For the shared project, prepare a JSON file, check the changes and propose them through GitHub.
