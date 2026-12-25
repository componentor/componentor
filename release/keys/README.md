# The keys that releases are signed with

Every file here that ends in `.pub` is built into the program. A site installs only what one of them has signed (record 0012). The private halves are never here: they are in a keychain on one Mac.

`release/sign-release.sh --make-keys` makes them: one to sign with now, and one to change to later. Both must be here before the first release with updates (0.2.0) is built. A program without a key can't update itself, and says so.

**To change the key:** sign with the next one (`--key 2`), and with that one from then on: a site that has heard it doesn't listen to the one before any more. Then delete the file with the lowest number after a release that was signed with the next one, run `--make-keys` again, and commit both.
