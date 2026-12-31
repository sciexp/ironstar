# Live updates

The server renders HTML.
A page with live content, today `/todos`, `/runs`, and a dashboard page whose dataset is being ingested, is missing or could not be ingested, keeps one server-sent events (SSE) connection open, over which [Datastar](https://data-star.dev) receives HTML fragments and morphs them into the document.
The browser holds no application state; charts are web components.

The server never sends the change itself to a page.
After a commit the process publishes the event as a notification; the page's feed uses it only as a signal that a stream of its aggregate type has changed, reads the log again and sends the updated fragments.
As a fallback, it also reads the event log whenever no notification has arrived for 15 seconds.
A lost, late or duplicate notification delays an update by at most that interval and never makes a page incorrect, so notifications need no transaction and no outbox.
A page that reconnects gets the whole state with its first read; the feed does not resume from an earlier position.

More: [Live pages: notification, then re-read](../../crates/README.md#live-pages-notification-then-re-read), [`ironstar-live`](../../crates/ironstar-live/README.md).
