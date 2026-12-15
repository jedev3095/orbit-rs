# Orbit design prototype

Open **Orbit-prototype.html** in a browser. It is self-contained and needs no server or installation.

The prototype follows the design brief in [DESIGN.md](DESIGN.md), based on the latest `ui-design.md` from Downloads. It retains the launch sidebar and tests a more readable table, clearer selection feedback and restrained theme colours.

Try selecting Kestrel and Night bus, choosing an experience and pressing Launch. The queue is simulated and opens no game clients. Sign-in messages can be opened to inspect recovery. Account tools contain example import/export actions. Removal has an Undo button. Places, Activity and Settings contain working preview content.

Use **Preview state** at the bottom for empty, expired, offline, loading and 5,000-account scenarios. Settings offers blue, violet, light and system themes, plus compact row spacing. Every account is fictional sample data. The prototype does not read Orbit's vault, request passwords or contact Roblox.

Sample edits last until the page is reloaded. Theme and row-spacing preferences use a separate prototype localStorage key. Filters, sort and pagination appear in the URL.

`index.html`, `prototype.css` and `prototype.js` are the editable sources. Regenerate the self-contained file after editing those sources. Verification instructions and limitations are in [VERIFICATION.md](VERIFICATION.md).
