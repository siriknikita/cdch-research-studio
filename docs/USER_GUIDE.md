# User guide

CDCH Research Studio has four screens, listed in the navigation on the left (or on the
right, if you choose): **01 Single-image CDCH**, **02 Image difference**, **03 CDCH
comparison** and **04 Settings & about**. Each analysis screen has controls on the left
and results on the right. A status line at the top of the results always says what
happened last, in red if something went wrong.

Everything runs on your computer. Nothing is uploaded, and the program works without an
internet connection.

## Simplified mode (default)

At first start the Studio shows the **simplified mode**, which reproduces the original
CDCH Workbench page exactly: the same three screens (01 CDCH зображення, 02 Різниця
зображень, 03 Різниця CDCH), the same controls, texts, defaults, messages and exported
files. One difference: results update by themselves whenever you change an image, the
centre, the angle step or another parameter, so there are no generate / recompute buttons. Its navigation is a column of tabs on the left; **« Згорнути** narrows it to the
screen numbers, and **Ctrl+1/2/3** switch screens. Press **Розширений режим** at the bottom
of the navigation for the advanced interface described below; in the advanced sidebar,
**Simplified mode** returns. The Studio remembers the last mode.

## Opening images

Press **Open image…** (or **Open A… / Open B…**), or press **Ctrl+O** (⌘O on a Mac); on
the comparison screens **Ctrl+Shift+O** opens B. Supported: PNG, JPEG, WebP, BMP, TIFF,
GIF (first frame). Limits: 16,384 pixels per side, 100 megapixels, 512 MB per file. You
can also start the program with image files as arguments: the first one opens everywhere
as A, the second as B.

Below each image the Studio shows its size, format and colour type, and whether it has
transparent pixels. How transparency is handled is chosen once, in Settings (default:
ignore it, as the original research pipeline did).

## 01 · Single-image CDCH

![Single-image screen](screenshots/single_light.png)

1. Open an image. The centre is set to the **archived centre** (w // 2, h // 2) and the
   CDCH is computed immediately.
2. Move the centre: **click the image**, type **Centre X / Y** (decimals allowed), or use
   **Image centre** (w/2, h/2), **Archived centre** (w//2, h//2) or **Centre by
   intensity** (centroid of the pixels whose brightness lies in [Min, Max]; the "find
   centre" button of the original tool).
3. Choose the **angle step**: 1° gives 360 rays (detailed); 30° gives 12 rays (fast).
4. With **Recompute automatically** on, results update a moment after each change. Turn
   it off to recompute only with **Compute CDCH** (or Ctrl+Enter / F5).
5. **Preprocessing:** "Original pixels" uses the file's pixels unchanged. "Fit within
   500 × 500" reproduces the size the Workbench used for this screen. The note under the
   control shows the size actually analysed.

**Reading the CDCH map.** Each column is one ray, starting at 0° (up) and going
clockwise to 360°. Each row is an intensity (0 at the bottom, 255 at the top). Brightness
is the cumulative fraction F: how much of the ray is at or below that intensity. A ray
over dark pixels turns white low in its column; a ray over bright pixels stays dark until
high up. Point at the map to read F, the count and the cumulative count; click to select
that ray.

**Ray inspector.** The selected ray is drawn in yellow on the image. The charts show its
cumulative histogram F(b) and its sample counts; the table lists all 256 values exactly
as computed.

**Export results…** writes a folder with the matrix (CSV and NumPy), the counts, the ray
lengths, the map (PNG) and a manifest. **Save map as PNG…** saves just the picture.
**Reset to defaults** restores the archived centre, 1°, original pixels.

## 02 · Image difference

![Image-difference screen](screenshots/difference_light.png)

The difference is **D = A − B**, pixel by pixel, for the chosen **intensity measure**:

| Measure | D |
|---|---|
| Luminance (Rec. 601), default | (0.299 R + 0.587 G + 0.114 B) of A minus the same for B |
| Mean of R, G, B differences | ((R_A − R_B) + (G_A − G_B) + (B_A − B_B)) / 3 |
| Red / Green / Blue channel | that channel of A minus that channel of B |

Pixels with |D| ≤ **tolerance** count as unchanged; above it, D > 0 is **red** (A brighter)
and D < 0 is **blue** (B brighter). The tolerance is in measure levels (0–255) or, with
the check box, percent of 255. **Swap A and B** exchanges them, which swaps red and blue.

**If the sizes differ**, the Studio does not compare until you choose how to align the
images: resize B to A, resize A to B (both bilinear), or crop both to the common top-left
area. The choice and what it did are shown under the maps and recorded in exports.

**Maps.** A, B and the difference map share one zoom and scroll position (**Fit, 1:1, 2×,
4×**). Point at any of them to read both pixels and D. The default *diverging* style
fades from white (unchanged) to red or blue in proportion to |D|. "Colour scale auto"
makes the largest |D| fully saturated; "fixed" saturates at 255, so maps of different
pairs are comparable. The *Workbench overlay* style reproduces the original tool's picture
(image A where unchanged, black-to-red / black-to-blue elsewhere).

**Statistics and distributions.** The counts and percentages of red, blue and unchanged
pixels, mean D, mean |D|, RMS, and the extreme values. The two bar charts show the
magnitudes |D| of red and of blue pixels separately, as a fraction of **all** pixels per
bin. The cumulative chart shows, for each colour separately, the fraction of that
colour's pixels with |D| up to each level (each curve ends at 1).

*This screen compares pixels. It says nothing about CDCH; for that, use screen 03.*

## 03 · CDCH comparison

![CDCH comparison screen](screenshots/comparison_light.png)

Both images' CDCHs are computed by Ferris with the same angle step and centre rule, and
their **values** are compared: **Δ = F_B − F_A** (B minus A, as in the Workbench). Red in
the Δ map means B has more of its ray at or below that intensity (B darker there); blue
means less.

* **Ray centre:** each image's archived centre (default), each image's midpoint, or the
  same relative position as the centre on screen 01.
* **Preprocessing:** original pixels, or "resize both to 256 × 256" (what the Workbench
  always did).
* **Use pair from Image difference** copies A and B from screen 02.

Results: maps of A, B, Δ and |Δ| (point to read all three values; click to inspect a ray),
metrics (MAE, RMSE, max |Δ|, mean Δ, share of cells that differ, matrix size, centres),
mean |Δ| by angle and by intensity, the distribution of Δ, and the ray inspector with F_A,
F_B and Δ for one ray. Parameter changes do not recompute automatically here; the status
line tells you when the shown result is out of date.

## 04 · Settings & about

Theme, interface size (80–200 %), collapsing the navigation, moving it to the right,
**presentation mode**, transparency handling, whether exports record file names, the list
of keyboard shortcuts, and version information (including the exact Ferris version and
commit). **Restore standard layout** undoes all layout changes.

## Presenting in a video call

Turn on **presentation mode** (Ctrl+Shift+P). The interface grows by 25 %, the
navigation shrinks to large numbered buttons centred vertically, and no control sits at
the top edge, where meeting toolbars usually appear. If meeting controls cover the left
edge, choose "Navigation on the right side". **Exit** at the bottom of the navigation
(or Esc) returns to normal.

## When something goes wrong

| Message | What to do |
|---|---|
| "This file is not a supported image" / "damaged" | Open a PNG, JPEG, WebP, BMP, TIFF or GIF file that opens in other programs |
| "The centre must lie inside the image" | Use a value between 0 and width − 1 (height − 1), or press Image centre |
| "A and B differ in size…" | Choose an option under "If the sizes differ", or open equally sized images |
| "No pixels have luma in [min, max]" | Widen the range for Centre by intensity |
| "Saved preferences were damaged" | Nothing; defaults are used and the old file is kept as `settings.json.corrupt` |
