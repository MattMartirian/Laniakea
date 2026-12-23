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
within 350 ms without moving 5 px is a tap and plays or pauses; moving further makes it a drag. Keys: Space or K
play and pause, Shift with the arrows jumps 5 s, M mutes, F full screen; zoom, rotation and pixel art are the
viewer's own. The volume is remembered.
