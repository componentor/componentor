# Send *email*

Your site sends invitations and other emails through the plugin **Email**, which comes with Componentor. [Install it](plugins.md) under **Plugins**, open its settings, and choose who sends for you: a mail server of your own, or a supplier such as SendGrid.

Then send a test to yourself from the same page. If an email can't be sent, the page says why, and tries again for three days.

## A mail server in your own network

Is your mail server on the same machine as the site, or in your office? Then whoever runs the server must allow it first. A plugin should never be able to look around in your network, so this can't be done in the dashboard.

**If you downloaded Componentor,** open the file `storage/settings.env` in the folder of your site, which is `Componentor` in your home folder. Add a line of its own: `COMPONENTOR_MAIL_SERVERS=localhost:25`. Save the file, stop Componentor and start it again.

**With Docker,** add it to the long line that starts Componentor, before the name of the image: `-e COMPONENTOR_MAIL_SERVERS=mail.office.lan:25`. Remove the old container first, as when you [update](update.md#with-docker). There, `localhost` is only the container itself, so write the name or the address that the mail server has in your network.

- Write the name exactly as you will type it in the settings of the plugin, with its port.
- Several have a comma between them: `localhost:25,mail.office.lan:587`.
- An address is fine too: `10.0.0.5:25`.

Then save the settings of the plugin again.

**Without encryption:** many mail servers inside have no certificate. Choose **None** under **Security**, and leave the username and the password empty. The site never sends a password without encryption.

**If it still doesn't work:**

- *“… is in the server’s own network”*: the name and the port must be the same in both places.
- *“There is no secure connection”*: the certificate must be for the name that you typed, and from an authority that the machine trusts.
- An address where a cloud keeps the keys of its servers is never allowed.
