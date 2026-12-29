# Security policy

Laniakea is in early development and has not been audited. Only the latest version gets fixes.

## Reporting a problem

Please don't open a public issue for something that could expose somebody's files. Use **Report a vulnerability** in the
*Security* tab of the repository, which only the maintainer can read. Say what version it is, what an attacker needs, and
how to repeat it. Use a library made for the occasion: never send your own library, headers or passwords.

It is a project of one person, so there is no promised time to answer and no reward. Whoever reports a problem is named in
the changelog when it is fixed, unless they ask not to be.

## What counts

- Reading anything of a locked zone, or of a folder or file with its own password: contents, names, tags, thumbnails.
- Protected data, or keys, left readable on the disk, in a log, in a crash dump or in a backup.
- A file that, once imported, does something outside the process that decodes it.
- Another web page or another user of the computer using the app's local service.
- Losing or damaging files.

## What it does not protect from

- Malware running as the same user while a zone is unlocked, or that waits for the password to be typed.
- Somebody looking at the screen, or using the computer with a zone unlocked.
- Old copies of a file that an SSD, a backup program or a synchronized folder kept from before it was protected.
- A weak password: with the files in hand, somebody can try as many as they want.

What can be told from the files of a locked library, without its password, is listed in
[docs/protected-zones.md](docs/protected-zones.md#7-what-can-be-seen-without-the-password).
