# Install Air on an existing Stalwart instance

[简体中文](install.md) · [Project overview](../README.en.md) · [Stalwart applications](https://stalw.art/docs/management/applications/)

Tested with the built-in WebUI application on Stalwart Community 1.4.0. Rehearse the change on a test instance first. You need a working Stalwart server and an alternate way to manage it if the UI fails to load.

## Replace the interface

1. [Build Air and verify both archives](../README.en.md#install-the-web-interface). Save the previous application package, checksum, application ID, mounts, resource URL, and update policy.
2. Copy the intact `webui.zip` into a versioned, read-only directory. Use a path visible to the Stalwart process, for example `file:///opt/air/0.1.1/webui.zip` **inside** the container. Keep the source archive separate.
3. On the existing WebUI application, change `resourceUrl` to that URL. Preserve the application ID, both mounts, permissions, and OAuth callbacks. Check that automatic updates will not replace the custom package.
4. Reload the application resources using the procedure for your server. The isolated tests restart a temporary process. Schedule an appropriate maintenance window for a live instance.
5. Open `/admin/` and `/account/`. Check assets, sign-in, OAuth redirects, regular-user permissions, sign-out, and theme switching. Stalwart injects the base path and OAuth metadata, so opening a static copy of the HTML will not exercise the login flow.

When serving a modified version to network users, provide a prominent, free [source link for the deployed revision](../README.en.md#license-and-attribution). Retain the license and notices.

## Native sign-in

Stalwart serves `/login` separately. To style this step, have your gateway insert these two same-origin tags once, immediately before `</head>` **only in the HTML response for that route**. Replace `HASH` with the fingerprint printed after `Native login stylesheet` during the build.

```html
<link rel="icon" type="image/svg+xml" href="/admin/air-mark-v1.svg">
<link rel="stylesheet" href="/admin/assets/air-auth-HASH.css">
```

If the upstream response is compressed, decompress it before inserting the tags. Preserve all original scripts, styles, authentication data, proxy headers, caching restrictions, and content security policy. Never cache a static copy of the login page.

After each upgrade, check that the page contains exactly one Air stylesheet reference, that both assets return HTTP 200, and that sign-in returns to the right application from each mount. Native sign-in uses its own light and dark switch. Additional palettes apply inside the application.

## Roll back

Remove the gateway tags first. Through the original application or your alternate management channel, restore the previous resource URL and update policy. Reload and verify account access and application settings again. Reverting UI assets leaves any saved changes to accounts and server configuration in place.
