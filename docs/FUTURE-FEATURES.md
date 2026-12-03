# Future features

Ideas the owner wants to build later. None of these is designed or planned yet. Each needs a design pass (brainstorm, then spec, then plan) before any code.

When new features are being discussed, start from this list.

## Block A — Image viewer before pasting

**Why:** the Windows 10/11 clipboard history (Win+V) shows images only as small thumbnails. You can't open, zoom, search, or edit them before pasting. Screenshots are the owner's second most common clipboard use, after links. Today Hikae's Space preview shows the full image inside the popup, scaled to at most about 60% of the popup height, with its OCR text and a "Copy text" button. It has no zoom, pan, flipping or image info.

Proposed order and split, agreed in principle on 2026-12-03:

### A1 — Viewer (one piece of work, mostly frontend)
1. **Zoom and pan.** Ctrl+scroll or +/− to zoom, drag to pan, and a key to toggle between "fit" and "actual size". Goal: read small text in a screenshot before pasting it.
2. **Flip with ←/→** between images while the preview is open, with a thumbnail strip. Goal: pick the right one among several similar screenshots.
3. **Search hits highlighted on the image.** When a search term matched through OCR, draw a box around that word on the image.
   - Backend change: OCR stores only plain text today (`ocr` table). It would also need to store each word's bounding box (`Windows.Media.Ocr` `OcrWord.BoundingRect`). That means a schema migration, and existing images need their OCR re-run or simply get no boxes.
4. **Info line:** pixel size, file size, source app, and when it was copied.

### A2 — Edit before pasting (its own design; a real mini-editor)
5. **Quick edit:** crop, and blur or black-out regions (passwords, names, emails), then paste the edited image. Decide whether the edit replaces the stored item or pastes a one-off copy.
6. **Paste smaller:** paste at 50%, or fit to 1280 px wide, so 4K screenshots stay readable in chat and email.

**Open questions for the design pass:**
- Does the viewer stay inside the popup, or open as a bigger window?
- Should A1-3 also highlight matches in the OCR text panel?
- Edits in A2: keep the original, the edited version, or both in history?

## Other backlogs
- Small deferred fixes from the v1 reviews: `docs/BUGFIX-BACKLOG.md` ("Nice to have").
- Manual checks still to run: `docs/QA.md`.
