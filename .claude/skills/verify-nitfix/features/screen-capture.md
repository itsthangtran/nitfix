# Screen capture

Scripts: `verification/scripts/screen-capture/{capture,text}.sh`. `sample.js` draws a QR code, a line of text and an sRGB square, which Preview shows while a real drag selects it.

- Give text recognition its own lease. The first run after a start of the guest loads its models for minutes.
- `capture-translate` needs Apple's language models. `translate.sh` downloads English and Spanish in System Settings when they are missing.
- Intents start these actions with `{"ticket": id}` and read the answer with `{"poll": id}`.
