# Tags

Status: design. Part 1 (the Public zone) is built; part 2 (protected zones) waits for them to exist in
the service. Decisions are Matt's, from 2026-12-22.

## Principles

- **A tag lives inside the zone that uses it.** There is no global list. A zone's tags are stored in that
  zone's own index, so a protected zone's tags are encrypted with it. Nothing outside the zone holds a
  hash or any other trace of a tag name (no way to guess "contrato" from the disk).
- **A locked zone has no tags.** The app cannot read them, not as a rule but because it has no key. On
  lock, that zone's tags leave memory and every cache, and a filter that used one drops by itself (an
  empty set, nothing is revealed). Counts, galaxy stars and suggestions follow the same rule.
- **The same name is the same tag.** Names are compared without case or accents. A tag that exists in
  two unlocked zones is one tag to the user, with a count per zone.
- **A tag made on a file takes the visibility of the file's zone.**

## Part 1: what a tag is (built, Public zone)

- Name: 1 to 64 characters, no control characters, no leading or trailing space. Unique ignoring case.
- A colour (optional) and the time of its last change; when two zones disagree, the later change wins.
- Create from the tags panel, or from a file's own panel while tagging it (a new name is created and
  assigned in one step). Assign and remove in bulk.
- Rename (a rename onto an existing name merges the two), delete, merge, colour.
- **Orphans.** A tag whose last file went away is an orphan. Created empty on purpose, or kept by the
  user, it is never asked about. Settings: always keep orphans, always delete them, or ask (the default;
  the question appears in the same widget as imports: "Tag X has no files. Keep it?").
- **Typos.** When a new name is close to an existing one (one edit for names of five letters or more,
  two for nine or more; swaps, drops, additions and one wrong letter), the app suggests the existing
  one. It is a suggestion, never automatic: without a dictionary "Recetas/Rezetas" and "Afecto/Efecto"
  look the same, so the user decides. Setting: do not suggest.
- **Filters.** Include (all of them), exclude, and "any of" groups: `A and C`, `A or B`, `not C`.
  Namespaces (`person/ana`) are not in this version.

## Part 2: protected zones (not built)

- Each zone stores its tags in its own encrypted index and is read through the key guardian.
- **On unlock**, a background pass, never blocking the app, compares the tags of every unlocked zone:
  same name, one tag. It never writes to a locked zone: what changed while a zone was locked is applied
  the next time it opens (a pending list kept inside the zone being changed).
- **Renames across zones.** Renaming "Contratos" in one zone, while another unlocked zone has its own
  "Contratos", asks once: join the two or keep them apart. If the other zone is locked, the question
  waits for its unlock. Setting: always keep names in step across zones, never, or ask.
- **Moving a file to a more visible zone** makes its tags visible there; a notice with Undo says so.
  Setting: always tell me, or not.
- Several protected zones are independent: only the unlocked ones contribute tags.
- **Choosing the zones of a tag.** In the tag editor each tag lists the zones it is in. Ticking a zone makes the
  tag in that zone's own index, empty and with its colour; unticking takes it out, but only where it has no
  files. A tag can only be sent to Public or to a zone that is open. A locked zone is listed, disabled, with
  a note to unlock it; its tags are never read or written. Giving a file a tag that exists only in another
  zone creates it in the file's zone, which is the permission the user gives by tagging.
- **Tag panel of a file.** It lists every tag the session can read, with a lock on the ones that come from a
  zone the file is not in.
