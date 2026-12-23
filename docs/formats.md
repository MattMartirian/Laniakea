# File formats

What the app imports, what it can show, and why some common formats are not there. A file is accepted when its
extension is on the list **and** its first bytes match (the name alone is never trusted). Nothing in an image is decoded
in the service: the media worker does it, without keys (process-isolation.md). Videos are not decoded by the app at all:
the player of the window plays them.

## Images

| Format | Extensions | Thumbnail and size | Shown in the viewer |
| --- | --- | --- | --- |
| JPEG | jpg, jpeg, jpe, jfif | worker | the file itself |
| PNG | png | worker | the file itself |
| GIF | gif | worker (first frame) | the file itself (animated by the browser; see below) |
| WebP | webp | worker | the file itself |
| BMP | bmp | worker | the file itself |
| TIFF | tif, tiff | worker | a PNG or JPEG the worker draws again (`/items/{id}/preview`, up to 4096 px), because a browser does not draw TIFF |
| ICO | ico | worker | the file itself |

TIFF could be imported before but not seen in the viewer; the preview route is what fixed that. ICO was added with the
`ico` feature of the `image` crate (pure Rust, same limits as the others).

## Videos

mp4, m4v, mov, webm, ogv, mkv, 3gp. The signature is checked (an ISO base media `ftyp` box, EBML for webm and
Matroska, `OggS`) and nothing inside the container is parsed by the app. Whether one plays depends on the codecs of the
window's player: H.264 with AAC, VP8 and VP9 with Opus or Vorbis, and AV1 usually do; HEVC depends on the machine.
A video the player refuses shows a message in the viewer, and keeps its place in the library.

## Left out on purpose

- **AVIF and HEIC/HEIF.** Decoding AVIF in the worker needs a C library (dav1d) and HEIC needs patent-encumbered
  codecs. Adding a native decoder to the process that handles untrusted files is the opposite of what the worker is
  for. They could be shown by the browser only, without thumbnails or sizes; that is a decision for later.
- **SVG.** It is a document that can pull in other files and, opened as a page, run scripts. Shown through an image tag
  it is inert, but a thumbnail needs a renderer (a large new dependency), and the browser would be drawing it from our own
  origin. Not safe enough for the gain.
- **Camera RAW, JPEG XL, PSD, AVI, WMV, MPEG, TS.** No decoder we would trust to run on untrusted files, or the player
  of the window does not play them.
