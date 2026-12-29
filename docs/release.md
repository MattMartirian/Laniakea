# Making a release

In PowerShell, with what [the README](../README.md#build-it-on-windows) asks for:

```powershell
cd ui
npm ci
npm run release
```

It leaves three files in `target/release-files`: the installer, the portable zip and `SHA256SUMS.txt`. They are not signed,
so Windows warns about an unknown publisher.

## The two versions

| | Installed | Portable |
| --- | --- | --- |
| Program | `Program Files`, or the user's own folder if they choose "only for me" | Wherever the zip was extracted |
| Library | Where the user says in the wizard | `mydata`, next to the program, always |
| Service settings | `%LOCALAPPDATA%\Laniakea\service` | `mydata\app\service` |
| Window profile | `%LOCALAPPDATA%\app.laniakea.desktop` | `mydata\app\window` |

Which one it is gets decided when it is built (the `portable` feature of `laniakea-desktop`), not by a file beside the
program: losing a marker would make a portable program write on a computer that was only borrowed.

The portable one:

- makes `mydata` on its first run, with the same structure as any library, and the wizard finishes it with the passwords;
- does not go by the path it wrote down, so the folder can move and its drive can change letter;
- refuses any other library. To bring one, restore a backup from Settings;
- does not start if it cannot write beside itself, or without the worker and the guardian there (as when it is run from
  inside the zip). It never uses another place instead.

Windows itself may still note that a program ran (recent files, Prefetch), in both.
