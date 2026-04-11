# Design System Specification: The Kinetic Void

## 1. Overview & Creative North Star: "The Kinetic Void"
This design system moves away from the cluttered, utility-first density of traditional developer tools toward a "High-Performance Editorial" aesthetic. We are not building a spreadsheet; we are building a cockpit. 

**The Creative North Star: Kinetic Void.** 
The UI represents a vast, deep-space environment where code is the light. By utilizing deep blacks (`#0e0e0e`) and vibrant, neon-gas accents, we create a high-contrast experience that focuses the developer's eye only on what matters. We break the "template" look through **Tonal Recess**: instead of drawing boxes, we carve functional areas out of the darkness using light and depth.

## 2. Colors & Surface Philosophy
The palette is rooted in absolute blacks and deep charcols to reduce eye strain, while the accents (Neon Purple, Cyan, Green) serve as functional beacons.

### The "No-Line" Rule
**Explicit Instruction:** Designers are prohibited from using 1px solid borders to section off major UI areas (Sidebar, Main View, Inspector). Boundaries must be defined solely through background color shifts.
*   **Sidebar:** `surface-container-low` (#131313)
*   **Main Workspace:** `surface` (#0e0e0e)
*   **Commit Panel:** `surface-container-high` (#20201f)

### Surface Hierarchy & Nesting
Treat the UI as a series of physical layers. We use **Nesting Depth** to indicate importance:
1.  **Level 0 (The Void):** `surface-container-lowest` (#000000) for the very back of the application.
2.  **Level 1 (The Floor):** `surface` (#0e0e0e) for the primary workspace.
3.  **Level 2 (The Raised Panel):** `surface-container` (#1a1a1a) for secondary UI elements like commit message boxes.
4.  **Level 3 (The Floating Detail):** `surface-bright` (#2c2c2c) for hovered states or active selection.

### The "Glass & Gradient" Rule
To escape the "flat" look, the Git Graph and Branch Visualizations should utilize a **Glassmorphism** approach. 
*   **Floating Popovers:** Use `surface-container` with a 20px Backdrop Blur and 80% opacity.
*   **Signature Gradients:** Main Action CTAs (e.g., "Push") must use a linear gradient from `primary` (#d095ff) to `primary-container` (#c782ff) to provide a "pulsing" energy to the action.

## 3. Typography: The Technical Editorial
We pair the high-end, wide-aperture **Manrope** for headers with the Swiss-style precision of **Inter** for data.

*   **Headlines (Manrope):** Used for repository names and major section headers. The bold, geometric nature of Manrope provides the "Editorial" feel.
*   **Body & Labels (Inter):** Used for code diffs, commit hashes, and file paths. Inter’s tall x-height ensures legibility at small sizes (label-sm: 0.6875rem) during complex merge conflicts.
*   **Intentional Asymmetry:** Use `display-sm` for the current branch name, positioned with generous whitespace, while keeping commit metadata in `label-md` to create a sophisticated scale contrast.

## 4. Elevation & Depth: Tonal Layering
We do not use structural lines. We use physics.

*   **The Layering Principle:** Depth is achieved by "stacking." A "Commit Card" should be `surface-container-low` sitting on a `surface` background. The shift in hex code provides enough "lift" for the human eye without visual clutter.
*   **Ambient Shadows:** For floating modals (e.g., Command Palette), use an extra-diffused shadow: `box-shadow: 0 20px 40px rgba(0, 0, 0, 0.4);`. 
*   **The "Ghost Border" Fallback:** If a separation is required for accessibility (e.g., a code diff block), use the `outline-variant` token at 15% opacity. **Never use 100% opaque borders.**
*   **Atmospheric Glow:** Interactive elements like the "Active Branch" should emit a subtle glow using a drop-shadow tinted with the `secondary` (#00e3fd) color at 10% opacity.

## 5. Components

### Buttons & Actions
*   **Primary (Push/Commit):** Gradient fill (`primary` to `primary-container`), white text, `md` (12px) corners.
*   **Secondary (Fetch/Pull):** No fill. `Ghost Border` (outline-variant at 20%) with `on_surface` text.
*   **Tertiary (Settings/Icons):** No fill, no border. Subtle background shift to `surface-bright` on hover.

### The Git Graph (The Signature Component)
*   **Nodes:** 8px circles using `primary`, `secondary`, and `tertiary` for different branch paths.
*   **Connecting Lines:** 2px width. Use `on_surface_variant` at 40% opacity for inactive branches to keep the focus on the current head.
*   **Refined Spacing:** Increase the vertical spacing between commit nodes to 32px to allow the "Editorial" layout to breathe.

### Input Fields & Search
*   **Styling:** Use `surface-container-highest` (#262626) with a bottom-only "Ghost Border." 
*   **States:** On focus, the bottom border transitions to 100% `secondary` (#00e3fd) with a 4px outer glow.

### Cards & Lists (The "No-Divider" Rule)
*   **Forbid Dividers:** Do not use lines to separate commits in a list. 
*   **The Solution:** Use a 4px vertical gap and alternate background colors slightly between `surface` and `surface-container-low`, or simply use generous whitespace (`body-lg` leading).

### Branch Chips
*   **Visuals:** Pill-shaped (`full` roundedness), low-opacity background of the accent color, high-opacity text. (e.g., Cyan background at 15% with 100% Cyan text).

## 6. Do's and Don'ts

### Do
*   **Do** use `8-12px` (md/lg) roundedness for all containers to soften the "brutal" dark theme.
*   **Do** prioritize whitespace over lines. If the UI feels cluttered, increase the padding, don't add a border.
*   **Do** use `tertiary` (#afffd1) for success states and "Clean" indicators.

### Don't
*   **Don't** use pure white (#ffffff) for long-form text; use `on_surface_variant` (#adaaaa) for secondary metadata to maintain the "Void" atmosphere.
*   **Don't** use standard "Drop Shadows." Use tonal shifts and high-blur ambient shadows only.
*   **Don't** use "Alert Red" for everything. Use `error_dim` (#d73357) for a more sophisticated, less alarming "Caution" state.