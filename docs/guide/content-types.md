# Make *a content type*

Your site has posts and pages from the start. If it has many of something else, such as recipes, trips or people who work with you, make a content type for them. It gets a place of its own in the dashboard, and a form with just what each of them needs.

You make the form by building it. What you see is what whoever writes will see.

It takes an administrator, and JavaScript in the browser.

## Make one

1. In the dashboard, choose **Content types**.

2. Write what you call them, such as “Trips”, and choose **Make it**. You get an empty form. Every trip has a title and a text already.

3. Press **Short text** in the list of fields, and write what it should be called, such as “Country”. It's in the form at once.

4. Add the others in the same way. You can also drag a field to the place where you want it. On a phone, choose **Add a field**.

5. Choose **Publish**, and then **Write one**.

Until you publish, nobody else gets the new form. Those who write have the one from before.

## The fields

- **To write:** short text, long text, formatted text, a number, a date, a link or a color.
- **To choose:** one of several, some of several, or yes and no. Write the choices one after another with **Enter** between them, or paste a list with one on each line.
- **To put fields together.** A **list** has as many rows as somebody wants, such as the days of a trip, and each row has the fields that you put in it. A **mixed list** has rows of different kinds. A **group** has its fields once.
- **Pictures:** one, or several together.
- **From your site:** other posts and pages, or people.

Press a field in the form to change it. You see its name, a help text, and whether it must be filled in. The rest is under **More**. There a list can have its own word on the button for a new row, such as “Add a day”, and a field can be shown only when another one has a certain answer.

## Move, copy and take away

- **With a mouse:** drag the field. What you drag says where it lands.
- **With a finger:** drag the handle to the left of the field, or hold the field for a moment and then drag it.
- **With the keyboard:** go to the handle and use the arrow keys. Up and down move the field, right puts it in the list above, and left takes it out again.
- **Without dragging:** the three dots at each field have all of it, with **Duplicate** and **Take away**.

**Undo** and **Redo** are at the top. Every change is saved at once, and **History**, under the three dots, has them all. If somebody else works on the same form, you see what they do.

## Show them on your site

Every one you publish has an address of its own, and visitors see its title and its text there. For the fields, make a design. You find both buttons at the top of the page of the content type, under **On the site**, once it's published.

1. Choose **Make a design with the fields**. You get a [template](templates.md) with every field in it, in the page builder.

2. Move, change or take away what you like, and choose **Publish**. All trips look like that now, also those you write later.

3. Choose **Make a page that lists them**. You get a page with the newest ones beside each other, and visitors go from there to each of them. Its address is like `/all-trips`, and you can change it under the settings of the page.

A field that you add later isn't in the design by itself. Open the design, and drag it in from **Add**, where the fields have a place of their own.

- **A field that nobody has filled in** isn't there for visitors, and neither is one that was hidden by its condition. The heading above a list goes with it.
- **A list** is shown one row at a time. Click on something in the first row to change it, and all rows change. What a row has is under **The row** in **Add**.
- **Yes and no** is shown as the name of the field when the answer is yes, such as “Sold out”.
- **A field that leads to another post or page** shows what it's called, with a link. Visitors only see those that are published.
- **A field with a date and a time** shows only the date.
- **A color** isn't in the design that you get, because its code says nothing to a visitor. You can drag it in yourself.

**For what needs no page of its own,** such as opening hours or the logos of your partners, turn on **Only shown inside other pages** in the settings of the content type. They have no address then, and visitors see them where a page lists them.

## When something is written already

Nothing that people have written is deleted when you change the form.

- **A new name** changes what people see. What is written stays where it is.
- **If you take a field away** that somebody has written in, **Publish** first says which field it is, and how many it's about. What was written is kept. The field is then under **Taken away**, and **Bring back** gives you both again.
- **If you move a field** into a list or out of one, what is written doesn't move with it. **Publish** says that too. Move it back, and it's there.
- **If you go back to 0.6.0,** nothing that is written is lost, but 0.6.0 doesn't show every kind of field. It can't use a form with six levels of lists inside each other, and then the page builder doesn't open there either. Take the innermost list away and publish before you go back.

You can take back that something was published, in the history. A content type can only be deleted when nothing is written in it.

## Let an AI tool do it

A [connected AI tool](ai-tools.md) can work with content types if you allow it to make them. Ask it, for example:

> Make a content type for our trips, with a list of days. Each day has a place and a text.

> Add a field for the price to the trips.

It changes the draft, and you look at it and publish.
