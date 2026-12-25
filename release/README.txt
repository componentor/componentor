Componentor: a website that you and your AI tools can edit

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

UPGRADE
  Stop the site, and start the new version. It copies the database first, into Componentor/storage/app/backups.

IF YOU CAN'T SIGN IN
      ./componentor-server login

This is a test version. Keep backups. More: https://componentor.com
