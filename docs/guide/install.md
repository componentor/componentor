# Install *Componentor*

It's one program that you download and start. It's free, needs no account and nothing else, and in a few minutes you have a site of your own.

**This is a test version.** Use it to look around and try things, and not for a real website yet.

Choose your way: [Mac](#on-a-mac), [Linux](#on-linux), [Windows](#on-windows) or [a server](#on-a-server-with-its-own-address).

## On a Mac

It works on macOS 11 and newer, with processors from both Apple and Intel.

1. Open the program **Terminal**: press Cmd and the space bar, type `Terminal`, and press Enter. A window opens where you write to your Mac. You only need to copy and paste.

2. Download Componentor and unpack it. Copy these lines, paste them into the window, and press Enter:

   ```sh mac
   cd ~
   curl -fLO {downloads}/componentor-{version}-mac.tar.gz
   tar -xzf componentor-{version}-mac.tar.gz
   ```

3. Start it:

   ```sh mac
   ~/componentor-{version}/componentor-server
   ```

   It works when you see this, with a longer link:

   ```text
   This site isn't set up yet. Open this link to do it:

     http://localhost:8000/dashboard/link#…
   ```

4. Copy the link into your browser. Now you can [set up your site and publish a page](first-page.md).

Your site runs as long as the window is open. Press Ctrl and C in it to stop. To go on later, do step 3 again. Everything is still there, in the folder `Componentor` in your home folder.

## On Linux

It works on Debian 10, Ubuntu 20.04 and newer, and on most others from the same years.

1. Open a terminal, and download Componentor. For most computers, with a processor from Intel or AMD:

   ```sh linux-x86_64
   cd ~
   curl -fLO {downloads}/componentor-{version}-linux-x86_64.tar.gz
   tar -xzf componentor-{version}-linux-x86_64.tar.gz
   ```

   For a processor of the ARM kind, such as in a Raspberry Pi with a 64-bit system:

   ```sh linux-arm64
   cd ~
   curl -fLO {downloads}/componentor-{version}-linux-arm64.tar.gz
   tar -xzf componentor-{version}-linux-arm64.tar.gz
   ```

2. Start it:

   ```sh linux
   ~/componentor-{version}/componentor-server
   ```

3. It shows a link. Open it in your browser, and [set up your site](first-page.md).

Press Ctrl and C to stop. Your site is in the folder `Componentor` in your home folder.

## On Windows

There's no program for Windows yet, but Componentor also runs in Docker Desktop, which is free for personal use and small companies. The same steps work on a Mac, where we have tried them. We haven't tried them on Windows yet.

1. Install [Docker Desktop](https://www.docker.com/products/docker-desktop/), open it, and wait until it says that it's running.

2. Open **PowerShell** from the Start menu. Copy this line, paste it, and press Enter:

   ```sh docker
   docker run -d --name componentor --restart unless-stopped -p 127.0.0.1:8000:8000 -v componentor:/app/storage -e APP_URL=http://localhost:8000 {image}:{version}
   ```

   The first time, it takes a minute to download. It has started when you see a long row of letters and digits.

3. Ask for the link that sets up your site:

   ```sh docker
   docker exec componentor /app/componentor-server setup
   ```

   ```text
   Open this link within 24 hours to set up the site:
   http://localhost:8000/dashboard/link#…
   ```

4. Open the link in your browser, and [set up your site](first-page.md).

Your site now starts together with Docker. To stop it and to start it again:

```sh docker
docker stop componentor
docker start componentor
```

## On a server with its own address

This part is for those who have looked after a server before. You need Docker, a domain name, and a program in front that takes care of HTTPS, such as Caddy or nginx.

1. Start Componentor with the address that your site will have, instead of `your-site.example`:

   ```sh server
   docker run -d --name componentor --restart unless-stopped -p 127.0.0.1:8000:8000 -v componentor:/app/storage -e APP_URL=https://your-site.example -e TRUSTED_PROXIES=gateway {image}:{version}
   ```

   - **Keep `127.0.0.1:` before the port.** Then only programs on the server itself reach Componentor. Otherwise strangers can get past the program in front, and pretend to be somebody else.
   - `TRUSTED_PROXIES=gateway` means that Componentor believes what comes through that port about who the visitor is. Without it, all visitors look like one, and share one limit for signing in.

2. Let the program in front send visitors on to port 8000, with the address that they asked for (the `Host` header) and the one that they come from (`X-Forwarded-For`). Caddy does both by itself. nginx needs these two lines: `proxy_set_header Host $host;` and `proxy_set_header X-Forwarded-For $remote_addr;`.

   If the program in front runs in a container of its own, on the same Docker network, write its address there instead of `gateway`.

3. Ask for the link, as in [step 3 for Windows](#on-windows), and open it.

<!-- from 0.3.0 -->
You sign in with a passkey, or with a password if your device has no passkeys. Both need HTTPS in front of the site, because your browser keeps you signed in only over an encrypted connection.
<!-- always -->

If the dashboard asks **Is there a proxy in front of this site?**, do as it says. A proxy is the program in front.

## Check the download

You can leave this out. Every file has a checksum: a long number that is another one if anything in the file is. This compares it with the file that you downloaded. On a Mac:

```sh mac
cd ~
curl -fLO {downloads}/SHA256SUMS
shasum -a 256 --check --ignore-missing SHA256SUMS
```

```text
componentor-…: OK
```

On Linux:

```sh linux
cd ~
curl -fLO {downloads}/SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
```

```text
componentor-…: OK
```

Then the file is whole. It doesn't tell who made it, because the checksums come from the same place.

## What your site tells us

Once a day, your site sends two things to componentor.com: a random number made only for this, and its version. That way we can count how many use Componentor, and you hear when there's a newer version. It never sends your site's address, name, content, users or settings, and we don't store the IP address that the call comes from.

Nothing is sent before your site is set up. You can turn it off during the setup, and later in the dashboard under **Settings** and **Version**. To turn it off for everything on a server, start Componentor with the setting `COMPONENTOR_CONTACT=off`.

<!-- from 0.2.0 -->
About four times a day, your site also asks GitHub for a signed list of our versions, to find out whether there's a new one. The request says nothing about you or your site, but like every site you connect to, GitHub sees the IP address of your server. This too begins after the setup. You can turn it off under **Updates**, or for everything on a server with `COMPONENTOR_UPDATES=off`. Then you don't hear about security fixes either.
<!-- always -->

## If something doesn't work

### It says “The site hasn't started yet”

It makes its database the first time, which takes a moment. Ask for the link again.

### Another program uses port 8000

Choose another number. Componentor remembers it, and the link follows:

```sh mac linux
~/componentor-{version}/componentor-server --port 8001
```

With Docker, use `127.0.0.1:8001:8000` and `APP_URL=http://localhost:8001` in the long line.

### The link doesn't work any more

It lasts 24 hours, and stops when there's a newer one. Let Componentor run, open one more terminal window, and get a new link:

```sh mac linux
~/componentor-{version}/componentor-server setup
```

### It says “No such file or directory”

Then the download wasn't finished. Look for an error in that step, and do it again.

### It says “This site has another address”

The page shows the right one. Open that.

### It says “There is no site at this address”

The address in `APP_URL`, in the long line, must be the one you use in the browser. The program in front must pass that address on, too. The log says what `APP_URL` is now:

```sh server
docker logs componentor
```

### Something else

Write to us and tell us what you see. Our email address is at the bottom of this page.
