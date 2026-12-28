# Video

What the app does with video files, and what it deliberately does not.

## Import and scan (Public only)

A file is taken as a video when its extension is `mp4`, `m4v`, `mov`, `webm`, `ogv`, `mkv` or `3gp` **and** its first bytes match
a container signature (`ftyp` box, EBML header, `OggS`). Nothing inside the container is parsed by the service:
untrusted video is only ever opened by the window's own player. Until the player has seen a video its size is
a placeholder (1280x720) and its length is unknown.

Videos stay in **Public**. A protected zone seals a file whole, in memory, which does not fit a video, so moving a
video there is refused and importing one into a zone is skipped. Sealing by blocks through the guardian (the
container format already allows it) is still to do.

## Seeking

`GET /api/items/{id}/file` answers `Range` requests (206 with `Content-Range`, 416 past the end) and says
`Accept-Ranges: bytes`. Only a single range is served; anything else gets the whole file. In a protected zone
the file is still decrypted whole before the range is cut, so this is correct but not efficient there.

## Thumbnails

The service cannot decode video. The window does: it plays the file in a hidden player, draws a frame and sends
it with `POST /api/items/{id}/thumb` (4 MiB at most). The media worker decodes that picture and draws it again, so
the stored thumbnail is never the bytes that arrived. The same pass reports the real size and length
(`POST /api/items/{id}/video-meta`, checked against sane limits).

"Use this frame as the thumbnail" in the viewer does the same with the frame on screen. The thumbnail it replaces
is kept next to it (`<id>.prev`, empty when there was none) until the next replacement, and
`POST /api/items/{id}/thumb/undo` puts it back.

A format the window cannot play (a Matroska file, HEVC) keeps the placeholder card, and the viewer says so.

## Player

Our own controls, not the browser's, so the wheel zooms and a drag pans like on images. A press that is released
within 350 ms without moving 5 px is a tap and plays or pauses; moving further makes it a drag. In pixel art mode
the frames are drawn on a canvas, because a playing video is scaled on the GPU and ignores `image-rendering`.

The state and actions live in `ui/src/lib/video-controls.svelte.ts`; the arithmetic is in `player-math.ts` and is
tested with `npm test` (Node's own runner, no extra dependency).

| Control | What it does |
| --- | --- |
| Volume | The amplitude is the square of the slider (80% is 0.64, half is a quarter, -12 dB), a gentle fit of the decibel curve; a cube like VLC's leaves the lower third nearly silent. The percentage shown is the slider's, and the presets 25, 50, 75 and 100% sit on it. It stops at 100%. Going above would need Web Audio, which for a cross-origin file only works if the service sends CORS headers; they are left off on purpose. |
| Speed | 0.2x to 5x from the panel, kept with or without pitch correction (`preservesPitch`). A click on the button goes 0.5x, 0.75x, 1x, 1.25x, 1.5x, 2x and back to 0.5x. Every video opens at 1x; only the pitch choice is remembered. A browser cannot play a video in reverse, so playing backwards pauses it and moves it back frame by frame, without sound. |
| Repeat a section | The button marks the start, then the end, then moves the nearest mark to where the video is (a time outside the section moves the mark on that side). Both marks can be dragged on the timeline: holding one moves it and does not seek. The panel clears the section and can **confine the player** to it: a click on the timeline outside the section is refused, and skips and frame steps stop at its ends. "Repeat the whole video" is separate. |
| Skip | 2, 5 or 10 seconds, back and forward; the last amount chosen is kept. |
| Frame by frame | Pauses and moves one frame. The frame length is measured from the frames shown (30 per second until it is). |
| Marks | B, or the pin button, flags the moment on screen. Marks show as numbered pins on the timeline and as a list above the tags in the details panel, where each can be renamed (pencil, double click; Enter keeps, Escape drops) or removed (with Undo). A click on a pin or a row goes to that moment. |

Full screen has two kinds, chosen from the panel of its button and remembered: the viewer as it is, and
**immersive**, where the video is enlarged to fill the screen and the title bar, the controls and the pointer hide
after three seconds without movement (any move or key brings them back). The video cannot be zoomed or dragged there unless
you turn on "Zoom and drag in immersive full screen" in Settings; choosing immersive again puts it back at 100%, centred.

A right click, or a click with Ctrl held, on a button with more choices opens a panel above it (the context-menu key does too). Arrows, Home
and End move through it, Enter or Space chooses, Escape closes only the panel.

Keys: every shortcut of the viewers is a modifier plus a key, never a bare key, so typing in a field and the focused
controls keep their own keys. The defaults all use Ctrl: Ctrl + Space plays and pauses; Ctrl + Left and Right step a
frame; Ctrl + Shift + Left and Right skip; Ctrl + [ and ] change the speed and Ctrl + \ puts it back to 1x; Ctrl + L
marks the section; Ctrl + Up and Down change the volume; Ctrl + M mutes; Ctrl + G opens a field to type a moment (a click
on the current time does the same: 83, 1:23 or 1:02:03); Ctrl + B adds a mark; Ctrl + F is full screen and Ctrl + Shift + F
the immersive kind; Ctrl + PageUp and PageDown go to the previous and next file. Escape (close) and Tab (move through the
buttons) are fixed. All the others can be changed in Settings, Shortcuts (`ui/src/lib/shortcuts.ts` has the list and the
rules): a combination needs Ctrl, Alt or Shift, cannot be one the system owns (Alt + F4, Ctrl + W...) and cannot repeat
another shortcut. The choice is saved in `localStorage` as only the combinations that differ from the default.
Volume, pitch mode, skip amount and the other choices
are remembered between videos (speed is not: each video opens at 1x).

## Marks

The marks of a video are rows of the `marks` table in the index of the zone that holds it (schema 20): moment in
milliseconds and a name of at most 120 characters, no control characters, 500 per video. A protected zone's index
is encrypted, so its marks are too; Public is the only zone with videos today. `GET /api/items/{id}/marks` lists
them; `POST` adds one, `POST .../{mark}/rename` and `.../delete` change one. Moving a video to the trash carries its
marks and length in the entry's note, and restoring it brings them back.

## Advanced mode (images and videos)

Settings, Behaviour, "Advanced mode" allows it; nothing shows until then. Once allowed, the viewers get a button
(Ctrl + Shift + A) that adds an "Advanced" block to the details panel and stays on or off as the user left it when
moving to another file. The block has the colour histogram (worked out in the page from the thumbnail, or from the
frame on screen for a video: it never leaves the page) and, for a photo, its camera data.

The camera data comes from `GET /items/{id}/exif`, which needs the same access as the file. The service hands the bytes
to the media worker (`Request::Exif`, process-isolation.md), which reads only a fixed set of Exif tags (make, model, lens,
date, exposure, aperture, ISO, focal length, flash, software, orientation, colour space, white balance, and the GPS position
as one "lat, lon" row), cleans the text and caps the rows. Nothing else of the file is passed on. The answer is shown and
forgotten: it is never put in an index, a listing or a zone's header, so a protected zone's index holds none of it. The
position is real data about where a photo was taken: it is shown only in this panel, when the user asked for the mode.

## Comparing two images

In the image viewer, the compare button (Ctrl + E) opens a small picker: the folders on the left (Public and the zones
that are open; a locked zone is not offered), the images of the chosen folder on the right. The image picked is a
visitor: it is drawn to the right of a draggable divider, over the main image, with the same zoom, position and rotation,
so a detail can be checked on both. Everything else stays the main image's: the title, the details panel, the tags and
the arrows. The visitor stays while the user goes to other files, until they leave the comparison. Nothing is written
anywhere. It needs the visitor's file, so it works with what the file route serves to this session.

## Starting paused or playing

Two switches in Settings choose how a file opens in the viewer: videos (Video section, off by default, so a video opens
paused) and animated GIFs (Images and GIFs section, on by default). A GIF always opens paused when motion is reduced.
