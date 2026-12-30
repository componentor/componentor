# *Hand out* a plugin

`componentor-plugin pack` makes a file such as `fresh-today-1.2.0.tar.gz`. It's the same one for your own site and for everybody else's. Put it where people can download it, or send it to them. There is no marketplace yet.

## Your key

Each plugin is signed, so that a site knows two things: nobody has changed the file, and the next version is from the same person. You get a key when you pack something for the first time.

```sh
componentor-plugin key
```

It shows the name of the key, its fingerprint, and the file that it's in.

- **Keep a copy of that file somewhere safe,** such as in a password manager. Without it, you can't make a new version that sites take without a warning.
- **Show it to nobody,** and don't put it in Git. Whoever has it can make plugins in your name.
- **Use the same key for all your plugins.** Then people say only once that they trust you.
- **Tell people your fingerprint** where they know that it's you, such as on your website. The site shows it when they install the plugin, and they can compare.
- **Don't call it `email` or `forms`.** Those come with Componentor, and people get a warning when another plugin has their name.
- **For another place,** such as a server that builds your plugin, set `COMPONENTOR_PLUGIN_KEY` to the path of the file.

If somebody else gets hold of your key, tell people. They choose **Stop trusting it** on the page **Plugins**, and your plugins are turned off there. Then delete the file, pack a new version, which makes a new key, and give people the new fingerprint.

## What people see

Before a plugin is installed, the page shows its name and description, everything that it wants to do and add, and who signed it. So:

- **Ask for as little as you can.** Each permission is a reason to say no.
- **Say in `README.md` why it needs what it asks for.** It goes with the plugin, and so does a file called `LICENSE`.
- **Write the `description` for whoever has never heard of it.**

## A new version

1. Give it a higher number in `version`.
2. Try it on a site that has the version before, with something in its tables.
3. Pack it.

- **Everybody goes over at once, and nobody notices.** The site starts the new version beside the old one and tries its examples. If something is wrong, the old one stays.
- **If it wants something new,** the page shows what, and an administrator must say yes.
- **People can go back,** and nothing is lost. That's why [a version can only add to its tables](plugin-json.md#tables), and why [an element that changes gets a new version](elements.md#when-you-change-it).

## Before you hand it out

- Does it work with what people really write: nothing at all, very long texts, `<b>`, and letters such as ø and 安?
- Does it work when nobody has filled in its settings?
- What does a visitor see when the other server doesn't answer?
- Are the columns about people marked with `person`, with names that people understand?
- Can everything be used with only a keyboard, and are the texts there in the languages of your users?
- Does it say something useful with an empty table?
