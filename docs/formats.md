# File formats

What the app can show, and why some common formats are not there. Any file can be imported: one that is not on these
lists is kept as it is, and the viewer says that it cannot be shown. A file is taken for one of these formats when its
extension is on the list **and** its first bytes match (the name alone is never trusted). Nothing in an image is decoded
in the service: the media worker does it, without keys (process-isolation.md). Videos are not decoded by the app at all:
the player of the window plays them. Songs are played by the window too; the worker only reads their tags and draws
their waveform.

## Images

| Format | Extensions | Thumbnail and size | Shown in the viewer |
| --- | --- | --- | --- |
| JPEG | jpg, jpeg, jpe, jfif | worker | the file itself |
| PNG | png | worker | the file itself |
| GIF | gif | worker (first frame, kept with its transparency) | on a canvas with the video controls; see below |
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

## Songs

mp3, wav, flac, ogg (oga), opus, m4a and aac. The signature is checked on the first bytes (`ID3` or an MPEG frame header,
`RIFF…WAVE`, `fLaC`, `OggS`, an `ftyp` box, an ADTS header) and the service never parses inside the file. Playing is up to
the window's player.

The media worker reads each song once, with no keys and a hard limit on time and memory, and gives back:

| What | How it is read | Notes |
| --- | --- | --- |
| Tags and properties | `lofty` | title, artist, album, year and the like; every other tag too, cleaned of control characters and cut to a sane length |
| Cover | `lofty`, drawn again by the image decoder | the front cover, else the first picture; it becomes the thumbnail. The embedded bytes are never served as they are |
| Waveform and spectrogram | `symphonia` | 1024 loudness peaks, a 768 × 128 spectrogram, and the real waveform (the lowest and highest sample of each bucket, 1200 buckets for the overview and up to 30,000 for the close-up, scaled so the loudest sample of the song is full height), kept as a small JSON beside the thumbnail |

`symphonia` decodes mp3, flac, wav, ogg Vorbis, aac and m4a (aac and alac). **It does not decode Opus**, so an Opus file
has its tags and cover but no real waveform; the viewer then draws a made-up one, the same for the same file. The
spectrogram is simply not offered for it.

What the worker read is kept next to the thumbnail and read again when the file's size or date changes. Songs stay out of
the protected zones until audio and video are supported there (0.2): a song cannot be moved into Privada or Oculta.

## Left out on purpose

- **AVIF and HEIC/HEIF.** Decoding AVIF in the worker needs a C library (dav1d) and HEIC needs patent-encumbered
  codecs. Adding a native decoder to the process that handles untrusted files is the opposite of what the worker is
  for. They could be shown by the browser only, without thumbnails or sizes; that is a decision for later.
- **SVG.** It is a document that can pull in other files and, opened as a page, run scripts. Shown through an image tag
  it is inert, but a thumbnail needs a renderer (a large new dependency), and the browser would be drawing it from our own
  origin. Not safe enough for the gain.
- **Camera RAW, JPEG XL, PSD, AVI, WMV, MPEG, TS.** No decoder we would trust to run on untrusted files, or the player
  of the window does not play them.

## Animated GIFs

A GIF is an image to the library but plays like a video to the person. When the viewer opens one, the window's own
decoder (`ImageDecoder`, nothing is sent anywhere) reads its frames and how long each one lasts, and the picture is
drawn on a canvas. Until that is ready, and for a GIF with a single frame, the file is shown as an ordinary image.

The canvas keeps the transparency of the file, because every frame is cleared before it is drawn. The bar and the keys
are the ones of a video: play and pause, the timeline, skipping, the speed, repeating a section or the whole GIF,
confining the playhead, going to a moment, and frame by frame (which steps through the real frames, not a guessed
length). Zoom, drag, rotate, pixel art and full screen work as for any picture. Left out because a GIF has no sound or
file of its own to keep marks in: volume, pitch, pinning moments and "use this frame as thumbnail".

A frame that asks for 10 ms or less is held for 100 ms, as the browsers do. A GIF of more than 5000 frames is shown as a
still image rather than indexed. If the window has no `ImageDecoder`, every GIF stays an ordinary image.

The thumbnail is the first frame, as a PNG so its transparency stays, with a small "GIF" tag in the corner. The tag
goes on every GIF, since the library does not know which ones move without reading all their frames.

## Thumbnails that move, and small pictures

GIF thumbnails move while they are in view, six at a time at most (the others wait their turn and show the first
frame, with the same ".gif" tag). GIFs over 8 MB, and every GIF when motion is reduced, stay still. The switch is in
Settings, Images and GIFs. The moving thumbnail is the file itself, which the browser animates: it goes through the
same file route and access check as opening it.

The viewer's "Fit" enlarges a small picture up to 10 times so it does not open tiny, and the percentage shown is the
real size (100% is one pixel to a pixel, 931% is a small GIF filling the window). Double click goes between fit and
100%. A picture whose longest side is up to 200 pixels (a choice in Settings: never, 128, 200, 300 or 512) is drawn with
hard pixels by itself; the pixel art button turns that off for the picture on screen, or turns it on for any picture.
