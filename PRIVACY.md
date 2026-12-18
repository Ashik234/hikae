# Privacy

**Short version:** Hikae has no account, no telemetry and no servers. Your clipboard history
stays on your PC, encrypted. The only things that go online are listed below, and each one
can be turned off.

Hikae is open source, so every claim on this page can be checked in the code.

## What Hikae keeps

- **What you copy:** text, links, images and file paths, with the app it came from and when.
- **How you use each item:** when you last pasted it and how often you paste it or copy it
  again, so the items you use most come first.
- **Text read from images** (including the text of QR codes), so you can search screenshots.
  This is done on your PC by the OCR engine built into Windows; images are never uploaded.
- **Link titles and icons**, if link titles are on (see below).
- **Your boards and snippets, and your settings.**

Old items are removed for you: by default Hikae keeps at most 1,000 items, for 30 days.
Change this in **Settings › Privacy › History** (Keep at most, Keep items for). Items on
boards are always kept.

## Where it lives

Only on your PC, in your Windows user profile:

| Folder | What is in it |
|---|---|
| `%LOCALAPPDATA%\Hikae` | The history (`hikae.db`, including images and the search index) and its key (`db.key`). Hikae itself is installed here too. |
| `%APPDATA%\Hikae` | `settings.json` |
| `%LOCALAPPDATA%\dev.hikae.app` | Logs and the window's browser cache |

- **The history is encrypted.** The whole database is encrypted with SQLCipher. The random
  256-bit key is stored next to it, protected by Windows (DPAPI) for your user account.
  Settings are not encrypted; they hold no clipboard content.
- **If the key can't be unlocked** (for example, the profile was copied to another PC), Hikae
  starts a fresh history and keeps the old files, renamed, next to it.
- **Deleting it:** **Settings › Privacy › Clear history** removes every item that is not on a
  board. Uninstalling Hikae leaves your history in `%LOCALAPPDATA%\Hikae`, even with the
  uninstaller's "Delete the application data" option ticked (that option removes only
  `%LOCALAPPDATA%\dev.hikae.app` and the matching folder in `%APPDATA%`). To remove
  everything, quit Hikae and delete the three folders above.

## What never gets stored

- Copies that password managers mark as private (Windows clipboard formats
  `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory = 0`,
  `CanUploadToCloudClipboard = 0` and `Clipboard Viewer Ignore`).
- Anything copied from an app in **Settings › Privacy › Ignored apps**.
- Anything copied while recording is paused (**Settings › Privacy › Pause recording**).

**Secrets** you copy yourself (API keys, tokens, card numbers, private keys) are stored but
masked, left out of search, and deleted after 10 minutes by default
(**Settings › Privacy › Secrets › Hide and delete secrets**). Secrets you put on a board are
kept.

## What goes online, and how to turn it off

| What | Sent to | When | Turn it off |
|---|---|---|---|
| Link titles and icons | The website of a link you copied, and the site its icon is on | After you copy a link | **Settings › General › Fetch link titles and icons** |
| Update check | GitHub (asks for the latest version number) | Every 6 hours | **Settings › About › Check for updates automatically** |
| Downloading an update | GitHub | When an update installs | **Settings › About › Install updates automatically** (then updates install only when you choose) |
| Links you click | Opened in your browser | Only when you click (Report a bug, Suggest an idea, this page, licenses, a QR code link) | Don't click them |
| Analytics, crash reports, ads, accounts | Nowhere | Never | Hikae has none of these |

Like any web request, each of these lets the site see your IP address. Nothing from your
history is sent anywhere, except links: a copied link goes to its own website for its title,
and a QR code link opens in your browser when you click it.

With **Check for updates automatically** off, **Settings › About › Check for updates** still
checks when you ask.

### How link titles are fetched

To show a page's title and icon, Hikae fetches the page and then its icon. The icon
may be on another site (often a content delivery network), and a redirect can lead to
another site too. A failed fetch is retried once later. This sends the link to that site, so the fetches
follow strict rules:

- Only `http` and `https` links. Never `localhost`, IP addresses, or hosts that resolve to
  private, loopback or link-local addresses (checked at fetch time, and the connection is
  pinned to the checked address).
- Never links that look like they carry a secret: query parameters such as `token`, `key`,
  `sig`, `code`, `auth`, `password`, `secret`, `session` or `otp`, or long opaque path
  segments.
- A plain request with no cookies, no login and a User-Agent that names Hikae (`Hikae-LinkPreview/1.0`); a 3-second timeout,
  at most 256 KB read and at most 3 redirects. Nothing is fetched until you have seen the
  welcome window, which also offers to turn this off.
- Fetches go directly to the site; system proxies are not used (the address check above would
  not hold through a proxy). Behind a proxy-only network, link titles simply stay empty.

Turning it off applies only for new links: they show their domain and address only. Titles
and icons fetched earlier stay until the item is deleted.

## What Hikae can't protect against

Malware running as you. Windows unlocks the history key for any program running under your
account, so such a program can read your history, just as it could read your clipboard
directly. Hikae is not a password vault.

## Logs

Hikae keeps a log of what it does to help fix bugs: for example "update check failed", and
when items were saved or pasted, by item number and kind, never their content. Logs never
contain what you copied or text read from your images. They stay on your PC and are
only shared if you attach them to a bug report yourself.

## The website

Hikae's website, <https://hikae.vercel.app/>, counts visits with Vercel Web Analytics: which
pages were viewed, where visitors came from, and each visitor's country, browser, operating
system and device type, with no cookies and nothing that identifies you (see
[Vercel's privacy notice](https://vercel.com/docs/analytics/privacy-policy)). The site's
Download button asks GitHub for the latest version number. The Hikae app itself sends nothing
like this.

## Questions

Use **Settings › About › Report a bug**, or open an issue at
<https://github.com/Ashik234/hikae/issues>.
