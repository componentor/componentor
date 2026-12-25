# Back up and *upgrade*

A backup is one file with your whole site: pages, pictures and users. Make one now and then, and always before you upgrade. It doesn't happen by itself.

## Make a backup

Your site can go on running.

1. Open one more terminal window, and write:

   ```sh mac linux
   ~/componentor-{version}/componentor-server backup ~/site.tar
   ```

   It worked when it says:

   ```text
   The site is backed up
   ```

   Read the rest of the answer too. If something is wrong with a picture, it says so there.

2. Copy the settings of your site as well. The backup doesn't have them:

   ```sh mac linux
   cp ~/Componentor/storage/settings.env ~/site-settings.env
   ```

3. Move both files off your computer, to two different places, such as two USB sticks. If the disk breaks, a backup on the same disk is gone too.

**Keep them private.** The backup has everyone's email address and all your drafts, and the settings have the secret key of your site.

Next time, give the backup another name, such as `site-2.tar`.

### With Docker

```sh docker
docker exec componentor /app/componentor-server backup /app/storage/backups/site.tar
docker cp componentor:/app/storage/backups/site.tar site.tar
docker cp componentor:/app/storage/settings.env site-settings.env
```

The two files are now in the folder where you stand. Move them off your computer.

## Get a backup back

Your site becomes as it was when you made the backup. Everyone is signed out, and AI tools must be connected again.

1. Stop your site: press Ctrl and C in the window where it runs.

2. Put the backup in its place:

   ```sh mac linux
   ~/componentor-{version}/componentor-server restore ~/site.tar
   ```

   It checks the whole file, tells you what will happen, and asks first. Answer `y` for yes. It worked when it says:

   ```text
   The site is restored
   ```

3. Start your site again, and sign in as you always do.

The site that was there is kept too. After 90 days it's deleted by itself, but only when your site has everything that is in it and there is another copy. Most have something of their own, such as a text from after the backup, and stay until you delete them.

### With Docker

Go to the folder with the backup, `site.tar`. This sends the file to Componentor:

```sh docker
docker stop componentor
docker run -i --rm -v componentor:/app/storage {image}:{version} restore - --force < site.tar
docker start componentor
```

It doesn't ask first, so make sure that it's the right file.

PowerShell on Windows doesn't understand `<`. Write `cmd` and press Enter before you paste the lines. We haven't tried this on Windows yet.

### On a new computer

[Download Componentor and unpack it](install.md), but don't start it yet. Put both files in your home folder, first the settings and then the backup:

```sh mac linux
~/componentor-{version}/componentor-server restore:settings ~/site-settings.env
~/componentor-{version}/componentor-server restore ~/site.tar
```

```text
The site is restored
```

With Docker, go to the folder with the two files instead:

```sh docker
docker run -i --rm -v componentor:/app/storage {image}:{version} restore:settings - < site-settings.env
docker run -i --rm -v componentor:/app/storage {image}:{version} restore - < site.tar
```

Then [start Componentor](install.md) as you did the first time. You don't have to set up anything. If you've lost the settings, leave out the first line. Then everything comes back except your recovery codes.

<!-- before 0.2.0 -->
## Upgrade to a new version

The dashboard tells you when there's one. Updating is done by hand for now.

1. Make a backup, as above.

2. Stop your site.

3. [Download the new version and start it](install.md), as you did the first time. It finds your site by itself, makes a copy of the database, and brings it up to date.

You can delete the folder of the old version. Your site isn't in it. There's no promise that you can go back to an older version, so keep the backup.

After 90 days, older copies of the database are deleted by themselves, but never the newest. A copy with something that you removed since then, such as a person, stays until you delete it. The copies are in `Componentor/storage/app/backups` in your home folder, or in `/app/storage/app/backups` with Docker.

### With Docker

Remove the old container, and start the new version. Your site isn't in the container, but in the volume `componentor`, which stays:

```sh docker
docker stop componentor
docker rm componentor
docker run -d --name componentor --restart unless-stopped -p 127.0.0.1:8000:8000 -v componentor:/app/storage -e APP_URL=http://localhost:8000 {image}:{version}
```

If you changed that line when you installed, change it in the same way here.

<!-- from 0.2.0 -->
## Upgrade to a new version

Small updates install themselves, and larger ones wait for you: see [Update your site](update.md). Before a larger one, make a backup as above and keep it. If you still have version 0.1.0, [upgrade once by hand](update.md#from-version-010).

Older copies of the database that Componentor makes before an upgrade are deleted by themselves after 90 days, but never the newest. A copy with something that you removed since then, such as a person, stays until you delete it. The copies are in `Componentor/storage/app/backups` in your home folder, or in `/app/storage/app/backups` with Docker.

<!-- always -->
## If something doesn't work

### It says that the site is running

Stop it first. With Docker, do that with `docker stop componentor`.

### It says that the file is there already

Componentor never writes over a backup by itself. Choose another name.

### Your site is suddenly empty

Don't write anything in it. Stop it, and get your last backup back.
