# Video

What the app does with video files, and what it deliberately does not.

## Import and scan (Public only)

A file is taken as a video when its extension is `mp4`, `m4v`, `mov`, `webm` or `ogv` **and** its first bytes match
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
| Volume | The slider follows a cubic curve like VLC's: half the slider is about a ninth of the amplitude. It stops at 100%. Going above would need Web Audio, which for a cross-origin file only works if the service sends CORS headers; they are left off on purpose. |
| Speed | 0.2x to 5x, kept with or without pitch correction (`preservesPitch`). Playing backwards is not offered: a browser cannot play a video in reverse. |
| Repeat a section | One button marks the start, then the end, then clears; the section shows on the timeline. "Repeat the whole video" is separate. |
| Skip | 2, 5 or 10 seconds, back and forward; the last amount chosen is kept. |
| Frame by frame | Pauses and moves one frame. The frame length is measured from the frames shown (30 per second until it is). |

A right click on a button with more choices opens a panel above it (the context-menu key does too). Arrows, Home
and End move through it, Enter or Space chooses, Escape closes only the panel.

Keys: Space or K play and pause; Shift with the arrows skips; `,` and `.` step a frame; `[` and `]` change the
speed and `\` puts it back to 1x; L marks the section; Up and Down change the volume; M mutes; F is full screen;
zoom, rotation and pixel art are the viewer's own. Volume, speed, pitch mode, skip amount and the other choices are
remembered between videos.
