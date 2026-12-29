Componentor: a website that you and your AI tools can edit
One program. Sign in with your fingerprint, choose what AI tools may do, and undo what you don't like.

START IT
  Open a terminal in this folder and run:

      ./componentor-server

  It prints a link. Open the link to set up your site.
  Press Ctrl+C to stop, and run the same again to go on.

  If another program uses the port, choose another: ./componentor-server --port 8001

WHERE YOUR SITE IS
  Everything is in the folder "Componentor" in your home folder. To use another folder, set APP_BASE_PATH.
  Settings, with the site's key, are in Componentor/storage/settings.env. Show that file to nobody.

BACK IT UP
      ./componentor-server backup /another/disk/site.tar
      ./componentor-server restore /another/disk/site.tar      (stop the site first)

  The backup doesn't have the settings. Keep a copy of settings.env in another place. On a new computer, put it back
  first:

      ./componentor-server restore:settings /another/disk/settings.env

UPDATE IT
  Small updates that fix mistakes install themselves. Larger ones wait until you choose them, in the dashboard under
  Updates or with:

      ./componentor-server update
      ./componentor-server rollback      (goes back to the version before)

  It copies the database first, into Componentor/storage/app/backups. You can also download the new version yourself,
  stop the site, and start the new one.

IF YOU CAN'T SIGN IN
      ./componentor-server login

This is a test version. Keep backups. More: https://componentor.com
