# 0009: Pictures and the media library

- **Status:** Approved by the founder on 2026-12-23, with these changes: SVG files are allowed, and suspicious ones are blocked. GIFs keep moving (Decisions 10 and 11). AI tools can also upload and delete (Decision 22). Built so far: steps 1 to 4, and the fixes from the reviews up to 24 December (step 5); see [As built](#as-built).
- **Date:** 2026-12-23
- **Scope:** Uploading pictures, using them in pages and posts, and the library that holds them. The founder decided that this is built before the first test version (0008, Decision 2). Video, sound, documents and drawing tools are not part of it.

**How to read it:** **Decided** points come from earlier records. Everything else is a recommendation with its reason, and an alternative where there is a real one. **Unverified** claims must be tested before we rely on them.

**In short:** you drag a photo into a page, straight from your phone or computer. Componentor turns it the right way, removes where it was taken, and makes small, fast copies for each screen size. It asks for a description for those who can't see it. An AI tool can find your pictures, look at them, put them in a page, upload new ones and delete old ones, and you can undo it.

---

## Decided earlier

- Media has a table of its own (0002), and one picture is one file whatever the language (0004, Decision 7).
- Pages get responsive pictures, made on the server (0001, Decision 47).
- Files are on the server's own disk, or in S3-compatible storage (0001, Decision 76). The core reaches them through the `Files` port.
- The right to upload already exists as `upload_files` (0002).
- Heavy work stays out of the way, with a limit (0001, Decision 76).
- Every drag shows what is being dragged. Icons are SVG and our own.

## Putting a picture in a page

1. **Four ways in:** drag it into the page, paste it, press the picture button, or pick one from the library. On a phone the button offers the camera and the photo album.
2. **It shows at once, while it uploads,** with its progress in the picture. Writing goes on meanwhile. If the connection breaks, it can be tried again without choosing the file anew.
3. **The picture is an element of its own in the page format** (0005, Decision 5), like a paragraph. So it can be moved, undone, marked when AI put it there, and opened in the website builder later. It has:
   - which picture
   - the description, or "only decoration"
   - a caption, if you want one
   - the width: as the text, or wider
4. **The description is asked for, never forced.** The edit screen shows which pictures lack one before you publish. *Why:* blind people and search engines depend on it, but a stop would make people write nonsense. The description in the library is the starting point, and each page can have its own, also in its own language.
5. **Posts and pages get a main picture.** It's shown at the top and in lists, and when somebody shares the link. The field type `image` (0001, Decision 22) starts to work with it, also for your own content types. *Not yet:* galleries.

## The library

6. **Media in the menu** shows all pictures as a grid, newest first, with search in names and descriptions. Several can be uploaded at once.
7. **Each picture shows where it's used.** Deleting one that is in use names the pages first. It goes to the trash for 30 days, and the pages show an empty place until it's restored.
8. **A picture can be replaced by a new version,** and every page that uses it gets the new one. The old one can be brought back for 30 days.
9. **Who can do what:** those who can write posts of their own can upload. They change and delete their own pictures. Editors and administrators manage everyone's. Contributors can use pictures, not upload.

## What happens to the file

10. **These can be uploaded:** JPEG, PNG, WebP, GIF and SVG. What a file is, is decided by its content, never by its name.
    - **iPhone photos** (HEIC) are usually turned into JPEG by the phone when a website asks for that. Reports differ between versions, so it must be tested on real phones (**unverified**). A HEIC file that arrives anyway gets a clear message about what to do. *Why not read it ourselves:* it takes a large library in C and touches patents.
    - **SVG is checked, and a suspicious file is blocked (decided by the founder).** An SVG file can contain scripts, so we look for everything that isn't drawing:
      - *Blocked:* scripts, event handlers, web pages inside the drawing, links that run code, anything fetched from another address, document types that define something (such as entities), and drawings that repeat themselves until they use up the memory. The uploader is told what was found and on which line.
      - *Left out of the copy:* harmless notes from drawing programs, the usual document type that only names the standard, and everything else that isn't on our list of what a drawing may contain. The list says what is allowed, not what is forbidden. *Why:* a list of what is forbidden always lacks the newest trick.
      - *A second wall, if the check has a hole:* visitors get a copy that we wrote anew. Pages show it as a picture, never as part of the page, because browsers run no scripts there. Its address forbids scripts too, for those who open it on its own.
    - **GIFs keep moving (decided by the founder).** The copies are moving WebP files, which are usually much smaller. Measured on 2026-12-23 with samples of our own: 27 % of the GIF for a film, 13 % for a recording of a screen, and 69 % for a film that the GIF format suits well.
      - *Limits:* all its pictures together count toward a limit of their own, because a small GIF can hold thousands. One that is too large is refused with the reason. It never loses pictures silently.
      - *A button stops it,* and it stands still for those who have asked their device for less motion. *Why:* accessibility rules ask for it (WCAG 2.2.2), and moving pictures make some people ill.
11. **Visitors never get the original.** They get new copies that we made, also of GIF and SVG files. *Why:* hidden data disappears, a file that pretends to be a picture can do no harm, and a phone doesn't download 10 MB.
    - **Where it was taken, and other hidden data,** isn't in the copies.
    - **It's turned the right way** and gets colors that all screens understand.
12. **The original is kept,** where only those who may edit it can fetch it. It still has its hidden data, and the library says so. *Why:* better formats come, and people should get back what they put in (no lock-in). *The price:* more disk space. *Alternative:* keep only a large copy. It saves space, but the original is then gone for good.
13. **The copies are WebP,** in widths of 320, 640, 960, 1280, 1920 and 2560 pixels, and never larger than the original. An SVG file has one copy, which fits every size. Each page tells the browser which there are. *Why WebP:* it's much smaller than JPEG and quick to make. *Later:* AVIF, which is smaller still but slow to make.
14. **Reading is done by Rust code only.** Strangers' files are where picture programs usually get broken into, so nothing written in C ever reads one. Making good WebP files does take Google's own library, in C, and it only sees pixels that we have already read. Licenses, read in the packages themselves on 2026-12-23:
    - `image`, `zune-jpeg`, `png`, `gif`, `image-webp`, `fast_image_resize` and `roxmltree` are MIT or Apache-2.0. `moxcms`, which reads color profiles, is BSD-3-Clause or Apache-2.0.
    - `libwebp-sys`, the bridge to Google's library, says MIT. We use it directly, and not through the `webp` package.
    - Google's library itself, `libwebp`, is BSD-3-Clause: its notice must follow every copy of the program, so it's in the container image. With it comes a free license to Google's patents, which ends for whoever goes to court over them.
15. **Limits, which can be changed:** 25 MB and 50 million pixels for each picture, 10 uploads at a time for each person and 4 for all of a person's AI tools together, 100 million pixels for all the pictures of a moving one together, and one picture in the works at a time on each copy of the server. *Why the pixels:* a tiny file can unfold into billions of them and use up the memory. The size is read before anything else is. *Changed by the founder on 2026-12-24:* it was 20 uploads at a time, shared by everybody. *Why:* two people with slow connections could take all 20 places and lock the others out. With a limit for each person, nobody can.
16. **The same file twice is stored once.** The person is told and gets the one that is there.

## Where the files are

17. **In `storage/` on the server's disk,** or in S3-compatible storage with a setting. Moving from one to the other is a command that can be stopped and started again.
18. **An address with a long random part,** such as `/media/9fK2…/960.webp`. It never changes its content, so browsers can keep it for good. *What to know:* whoever has the address can see the picture, also before the page is published. Nobody can guess it. *Alternative:* check at each view whether the page is published. That is slower for every visitor, and can't use a content delivery network.
19. **Deleted means deleted.** After the 30 days, the original and all copies are removed from the disk. A nightly job also removes what broken uploads left behind.
20. **A total for the space used** is shown in the library, with an optional limit for the site. Hosting needs the same number later (0002).

## AI tools

21. **An AI tool can find pictures, look at them, put them in a page, and write descriptions and captions.** To look, it gets a small copy. Everything it does in a page is marked and can be undone, as with text (0006).
22. **It can also upload and delete (decided by the founder).** The connection must have been allowed to, as for everything else that AI tools do (0006, Decisions 11 and 12).
    - **Uploading has a permission of its own,** and the same rules as for people: the same check of the file, the same limits, and the picture is marked as put there by AI. The person behind the connection must be allowed to upload too.
    - **Three ways in,** because tools differ:
      - *The file in the call itself,* for small ones.
      - *An address to send it to,* which the tool asks for. It works once, for one file, for a few minutes, and only for that connection.
      - *The address of a picture on the web,* which our server fetches. *The danger:* a tool that is tricked could make the server reach into the network it stands in. So only public HTTPS addresses work. Every address is checked again after each redirect, and the connection goes to exactly the one that was checked. The number, size and time are limited.
    - **Deleting moves it to the trash,** with the permission that posts need for it. A tool that may upload can take its own upload back without that permission, as long as nobody else has changed or used the picture. The tool is told which pages use the picture. Taking one away from a published page also needs the permission to publish (0006). A person can bring it back for 30 days.
    - **Only people delete for good before the 30 days are over,** as for posts and pages (0006, Decision 13). *Why:* text on a page can trick an AI, and then nothing is lost.
    - *Not yet:* making pictures with AI. A tool that can make them itself can upload them.
23. **What is written in a picture or its description is never an order.** The tools are told that it's content, as with the text of pages. Attacks through pictures are part of the tests.

## In the database

24. **The `media` table** from 0002, plus one for its earlier files. Migrations go both ways (0001, Decision 82). Going back removes no files.
25. **Which pages use a picture** is kept in `relations`, as 0005 says for links and shared sections, and is written together with the page.
26. **The file is saved first, then the row.** If the server stops between the two, there is a file that nobody uses, which the nightly job removes. The opposite, a row without a file, would be a broken picture.
27. **The API** gets the same operations, documented like the rest: upload, list, read, change, replace, trash and restore.
28. **Backup:** the command in 0008 (Decision 15) takes the pictures too, originals included.

## Testing

29. As everywhere: all four databases, three browsers, phones, and accessibility checks. In addition:
    - **Broken and hostile files:** cut off, with the wrong name, with false sizes, that unfold into too much, and files that are both a picture and a web page. Random damage to files runs for a fixed time in each release.
    - **Hostile drawings:** known attacks with SVG files from public collections, each blocked by the check. With the check turned off, the second wall must stop them in all three browsers.
    - **Moving pictures:** the length, order and transparency of each picture are right in the copies, and the button and the wish for less motion work.
    - **Hidden data:** a photo with a place in it, and proof that no copy has it.
    - **Turned photos:** all eight ways a camera can note.
    - **Fetching from an address:** private and local addresses, names that change between the check and the visit, redirects, and answers that never end.
    - **Broken connections, a full disk, and a server that stops** at each point of an upload.
    - **Speed:** what a 12-megapixel photo costs in time and memory. Pages must stay fast while it's worked on.
    - **Both kinds of storage,** with a small S3-compatible server in the tests.
    - **Real phones:** an iPhone and an Android phone, from the camera and the album.

## Build steps

Each step ends with something the founder can see or try.

1. **Files and copies:** the `Files` adapters, reading, turning, resizing and the limits. No screens. *You see:* the measured times and sizes for a few of your own photos. **Built on 2026-12-23;** see [As built](#as-built).
2. **The library:** upload, search, describe, replace and trash. *You can:* fill it from your phone. **Built on 2026-12-23;** see [As built](#as-built).
3. **Pictures in pages,** the main picture, and what visitors get. *You can:* publish a post with photos. **Built on 2026-12-23;** see [As built](#as-built).
4. **AI tools and the API.** *You can:* ask Claude to find a picture and put it in a page, to upload one and to delete one, and undo it all. **Built on 2026-12-23;** see [As built](#as-built).
5. **Security review,** then the fixes. The first round, of steps 1 and 4, is fixed.

The founder approved the design of the library and the picture element on 2026-12-23. It is at `/dev/design/media` in development. Approved with it: the menu says "Media", the grid crops pictures to 4:3 while an opened picture is shown whole, and a new post has a small empty place for a main picture that is easy to ignore.

## What the founder decided on 2026-12-23

| | Question | Answer |
|---|---|---|
| 1 | Keep the original file? | Yes (Decision 12). It takes more space |
| 2 | May somebody with a picture's secret address see it before the page is published? | Yes (Decision 18). It keeps sites fast |
| 3 | Refuse SVG, and keep only the first picture of a moving GIF, for now? | No. SVG files are allowed, and suspicious ones are found and blocked. GIFs keep moving (Decision 10) |
| 4 | May AI tools look at pictures and place them, but not upload or delete? | They may do all of it, also upload and delete (Decisions 21 and 22) |

## As built

### Step 1: files and copies

- **Two parts.** The package `componentor-pictures` takes a file and gives its copies, and knows nothing of the server. The server's `files` keeps files, and its `media` has the line, the room on the disk, and the programs that make the copies.
- **Files get a random key of 258 bits** (0001, Decision 51) and names of our own, such as `960.webp`. Nothing else can become a path, so no text from outside ever does.
- **The framework already had both kinds of storage.** `FILESYSTEM_DISK=s3` chooses the second. We took away the web addresses that the framework gives its disks. A file is written whole or not at all, also when the disk is full. A server that stops in the middle leaves a hidden file, which the nightly job in step 2 must remove.
- **A server in a container needs a volume that lasts,** or S3. Otherwise the pictures are gone after a restart. Nothing else has to be writable: SQLite keeps what it needs for a moment in the memory.
- **Photos are written with quality 80.** For PNG, GIF and WebP we try both an exact copy and one with quality 90, and keep the smaller. Moving pictures do the same for each picture in them. *Why:* without it, a recording of a screen became larger than its GIF.
- **A moving picture also gets a still one,** its first. Moving WebP and PNG files keep moving too. A picture that is shown for a hundredth of a second or less is shown for a tenth, as browsers do.
- **Colors become sRGB.** JPEG files with colors for print (CMYK) are refused with a clear reason. The extra brightness of HDR photos is lost.
- **Drawings are written anew from a list of what we know.** Drawings inside a drawing are blocked, and fonts inside one are left out.
- **A copy has a normal form.** It has no style sheets, no short ways to write things, and no value that a browser could read in another way than we do. What we don't know exactly is left out, and the uploader is told when it can be seen. The copy is then read again from the start, with every check, until it comes out as it went in. So a mistake in how we write something can't leave anything dangerous in it.
- **Drawings have limits of their own.** The file can hold 500,000 attributes, 100,000 comments and similar notes, and 100 named namespaces at once. Its styles can hold 500 rules and 20,000 selectors, and refer to parts 500,000 times. On top of that, all the work on one drawing counts its steps, and stops by itself after 40 million of them.
- **A drawing stays a drawing when it has only what costs as much as it looks.** Shapes and paths, plain colors, gradients with few steps, plain lines, groups, transforms, opacity, simple clips, and parts that are shown again. Text, filters, masks, patterns, arrowheads, colors that are mixed with what is behind them, and pictures inside a drawing can cost a browser far more than anybody sees. A drawing with one of those is saved as a picture instead.
  - *This is a technical change that was made after the review of 25 December.* The founder hasn't decided on it. Before, we gave every feature a weight, and allowed all of them. Each review found a drawing that was light to us and slow to a browser. The last one had 1,000 texts along curves, and took more than 30 seconds in Firefox and WebKit. Now nothing is allowed whose cost we would have to guess.
  - *One budget for the rest.* It counts the parts, the points, the length of the edges, how often a line can cross itself, how many times the whole area is painted, and the steps of gradients times how often they are used. Each has a limit of its own. Together they may not be more than one whole. A drawing that uses half of one limit has half left for all the others. Dots, dashes, curves that go on outside of the drawing, and nested drawings with askew sides count with what a browser does for them, and not with how little is written.
  - *Nobody has to do anything.* The browser of the person who uploads it draws it, and saves it as a PNG of up to 2,560 pixels, which can be seen through. That's as wide as our largest copy, so it's sharp on screens with double density. The person reads one sentence about it. Without scripts, and for AI tools, a sentence says how to do it.
  - *How many stay drawings:* 6,201 of the 6,802 that came with programs on a computer, which is 91 %. None of the others was too large. 480 have text, 71 a filter, 54 a mask, 21 mixed colors, 16 a picture and 11 a pattern. Some have several.
  - *A test with random drawings compares the budget with the browsers.* Half of them have one to three of the allowed features, as many as the budget lets through. The other half is put together from everything that a drawing can have. They are shown 2,600 pixels wide with double density, in Chromium, Firefox and WebKit, and none may take more than 10 seconds. A short round is one of the ordinary tests, and `npm run slow-drawings` does long ones. The last long round, on 26 December, had 1,200 drawings, and 1,073 stayed drawings. On Linux, with all three browsers at once on a busy computer, none was slow. The slowest took 3.3 seconds in Chromium, 7.4 in Firefox and 6.5 in WebKit, and half of them were shown within 0.5, 0.6 and 1.2 seconds. The busy computer is a part of those numbers: a drawing with nothing in it once took 4.6 seconds.
  - *The clock measures the drawing, and not the photo of it (corrected on 26 December).* Random drawing 26, with 40 lines and two gradients that start again and again, took 12 seconds in WebKit on Linux each time, and other drawings with as much in them took one to three. It wasn't the busy computer: it took as long with 1, 2, 4 and 8 processors, always on one thread. It wasn't the drawing either: it was on the screen after 0.5 seconds. The test asks the browser for a photo to know when it's done, and the browser packs that as a PNG. Many colors that change everywhere are hard to pack, 26 MB in this case. A finished picture with the same pixels took 9.3 seconds too. On a Mac it packs in another way, and took 0.9 seconds in all. Nobody who visits a page waits for that. So the test now lays a black veil over each drawing. The browser still has to draw everything, and the photo is black and packed in no time. The test also makes sure that it is black. Drawing 26 now takes 1.5 seconds, and 3.4 when the computer was at its busiest. Eight of the first 120 drawings were slow on the old clock then, and none of the eight on the new one. Our limits didn't change, so the same drawings stay drawings as before. The older numbers in this record had the packing in them.
  - *How we know that it still finds slow ones:* a drawing with 100 of those gradients on top of each other, all hidden under a plain shape, must be found in each browser. Most browsers draw once more for the photo, so the test sees more work than a visitor waits for, and never less.
  - *A busy computer shows fewer drawings in the same time,* and the short round failed because of that. Now each browser shows the first 30 however long it takes, and as many more as it can within 45 seconds. When a drawing is slow, the test says how long an empty one took right after it. The limit of 10 seconds is still time on a clock. With only one processor for the whole browser, some of the 30 came close to it.
  - *The risk that is left:* the limits are measured and not proven. A new version of a browser, or a slow phone, can need longer. It costs the visitor a slow page, and never the server anything.
- **What drawings lose:** movement, links, other looks for dark screens, and parts that hold web pages, which block the file.
- **A document type is left out when it only names the standard,** as many programs write it. Nobody asks the address in it. It's found in the text before anything else reads the file, and the reader itself still refuses every document type, so one that slipped through would stop there.
  - *Blocked:* one that defines anything, a second one, one in the wrong place, and one written in any other way than XML says.
  - *Old Illustrator files* can define names for their own notes there. They are blocked with a reason of their own. *Why not let them through:* it would mean unfolding those names, which is what attacks use, and we unfold nothing.
- **Tried on the same 6,802 drawings,** when all kinds still stayed drawings. All were accepted except one that is broken. 454 of them have a document type, and none of those defines anything. In Chromium, about 6,730 of the copies look the same as their files to the last pixel. The others are sizes of letters without a unit, which now have the size that the file meant, colors for dark screens, drawings that move, and edges that nobody sees a difference in.

**Measured in step 1,** in release mode on an Apple M5 Max that was busy with other work, 7 times each. The middle time, with the shortest and longest:

| File | Time | Memory | Largest copy | All copies |
|---|---|---|---|---|
| Photo, 12 megapixels, JPEG of 4.5 MB | 3.1 s (2.6 to 3.4) | 135 MB | 896 KB | 1.9 MB |
| Screenshot of a phone, PNG of 1.5 MB | 5.2 s (3.2 to 6.0) | 181 MB | 383 KB | 970 KB |
| Film of 60 pictures, GIF of 8.6 MB | 1.3 s (0.9 to 3.2) | 39 MB | 2.3 MB | 3.5 MB |
| Recording of a screen, GIF of 71 KB | 0.8 s (0.7 to 0.9) | 26 MB | 10 KB | 65 KB |

- **A real picture is never too large for the server.** All kinds have the 50 million pixels of Decision 15, and widths up to 2,560, also on a server with 512 MB. What doesn't fit in the memory is done in a file on the disk, which takes a little longer.
  - *A file in place of memory.* Large pieces of memory beyond what the picture may use are kept in a file without a name. It's gone when the picture is done, however that ends. It takes at most 2 GB, leaves 500 MB of the disk free, and must be on a real disk. Without a folder for it, the memory alone has to be enough. Then some kinds have fewer pixels, and the person is told how many.
  - *Why we have an allocator of our own for that.* The readers of the formats come from others, and ask for memory as every program does. The allocator is the one place where it can be decided where that memory is. *Why it's safe:* only the program that makes one picture uses it, and the server itself doesn't. Every piece comes from the system. Each has a part of the file to itself for as long as it lives, and the room on the disk is taken before it's used. The reasons are in `place.rs`, next to the code.
  - *How much memory follows the server.* When a picture starts, it gets what is free at that moment, less 60 MB for the rest of the site and 60 MB for what its program needs besides. It's never rounded up, and never more than 1 GB. A container's own limit counts, not that of the computer. With less than 40 MB, the person is asked to try again in a moment. `PICTURE_MEMORY_MEGABYTES` can make it less, and `PICTURE_WORK_FOLDER` says where the file is.
  - *While it works, the server looks at the memory* about seven times a second. When less than 40 MB is free, it stops the picture before the system stops something else. *Why:* before the review of 25 December, a picture got at least 252 MB, whether they were free or not.
  - *It's also a ceiling.* The allocator counts every piece that isn't in the file, however small, and gives no more than the limit. The writer of WebP is C and asks the system by itself, so on Linux the system watches over all of it as well.
- **Each picture is made in a program of its own.** This is a technical change that was made after the review of 24 December. The founder hasn't decided on it, and it changes nothing that people see. The server starts itself again with the word `picture-worker`, and gives it only the file. *Why:* a fault in a reader, a full disk under the file, too little memory, or a file that never ends would otherwise stop the whole site. Now each of them costs one picture, and the person reads that it didn't work.
  - *What it can reach.* It gets no settings, no secrets and no connection to the database. It runs as the same user as the server, so a fault that let somebody take it over could still open the files of the site. On Linux, neither it nor anybody else can look into the memory or the settings of the server's program.
  - *Its answer isn't trusted.* The server checks what kind of files come back, how many, how large each is, that they are what they say, and that all of them together have at most 80 MB.
  - *Later work:* on Linux, the system itself could keep the program from opening files and connections (Landlock and seccomp). It isn't built.
  - *It's always the same version as the server.* An upgrade can replace the program on the disk while the old server still runs. On Linux, the old one is started again all the same. Elsewhere the new one starts, sees that it was asked for another version, and ends. The log then says that pictures can be uploaded again after a restart.
  - *It never touches the site.* Before anything else, the program looks whether it's a picture worker. So it makes no folder, upgrades no database, and leaves what a backup or a restore is working on.
  - *On Linux* it says to the system that it's the first to be stopped when memory runs out. It also has limits for its memory and its processor time.
  - *On a Mac and on Windows* only our own allocator limits the memory, and what the writer of WebP takes isn't counted. On Windows there is also no file in place of memory. The time limit works everywhere. Windows hasn't been tried.
  - *When its time is over* it stops by itself. If it can't, the server stops it 5 seconds later. It also stops when the server is gone.
  - *In Kubernetes from version 1.28,* a container on a computer with cgroup v2 is stopped as a whole when one program in it is out of memory. *Tried that way* with 512 MB, of which the server and others already used 330: photos of 48 million pixels, also one that can be seen through, were saved in 5 to 7 seconds. One with 16 bits per color got a friendly answer. So did all of them with 400 MB in use, and one that was being made when something else took 150 MB more. The front page answered within 24 ms all the time, and nothing was stopped by the system. Before, the first of these photos ended the whole container.
  - *Tried in a container with 512 MB,* as it is delivered: another user than root, and nothing but its storage can be written. A worker that was stopped in the middle, and one that hung, gave a friendly answer. The site went on answering within 21 ms, the next picture worked, and nothing was left on the disk.
- **The reader itself says what it is about to read.** The third security review found photos that said one size to our check and another one to the reader, and so ended a server with 512 MB. Now a JPEG is opened by the reader first, which reads its beginning and stops. We ask it what it found, and nothing else is asked. GIF works the same way. For PNG and WebP, what the reader found is compared with what we counted on. If they differ, the file is damaged.
- **Pictures that can be seen through, tall ones and moving ones** have copies up to 2,560 wide as well. The largest copy has at most 12 million pixels, and the parts of a moving one are written one after the other.
- **Everything about one file must be done in one minute,** whatever kind it is, and then it's stopped within 5 seconds. The slowest real file took 21 with a whole processor to itself. An upload may wait longer than that for its turn. *Before the review of 25 December* it was two minutes and 15 seconds, and somebody could keep others waiting for that long again and again.
  - *Whoever had one that was stopped* comes after everybody else for an hour. With two in an hour, their uploads take a break until the first is an hour ago, and they read when they can go on. The dashboard doesn't send such a file again by itself.
- **Measured in a container with 512 MB,** before each picture had a program of its own. The files were made to be the worst of their kind, each with 50 million pixels. The memory is that of the whole container at its highest, with the parts of files that Linux keeps there and can drop at any time. So 536 MB means that it was full, and not that it was too little: nothing was ended.

| 50 million pixels each | 512 MB, 4 processors | 512 MB, 1 processor | 2 GB, 4 processors |
|---|---|---|---|
| Photo, usual colors (JPEG 4:2:0) | 2.4 s, 118 MB | 2.6 s, 141 MB | 2.8 s, 137 MB |
| Photo, full colors (JPEG 4:4:4) | 2.1 s, 93 MB | 3.3 s, 93 MB | 3.4 s, 99 MB |
| Photo that appears step by step (progressive 4:2:0) | 2.6 s, 252 MB | 2.6 s, 258 MB | 3.1 s, 339 MB |
| The same, 4:2:2 | 2.7 s, 301 MB | 3.4 s, 300 MB | 3.1 s, 397 MB |
| The same, 4:4:4 | 2.1 s, 375 MB | 2.2 s, 374 MB | 2.5 s, 455 MB |
| Photo in several scans, 4:2:0 | 2.8 s, 415 MB | 3.1 s, 415 MB | 2.7 s, 496 MB |
| The same, 4:4:4 | 8.2 s, 536 MB | 10.1 s, 536 MB | 2.5 s, 758 MB |
| PNG | 3.0 s, 154 MB | 3.4 s, 152 MB | 3.8 s, 229 MB |
| PNG that can be seen through | 3.2 s, 166 MB | 3.4 s, 166 MB | 5.0 s, 217 MB |
| PNG with 16 bits | 3.1 s, 170 MB | 3.8 s, 171 MB | 4.9 s, 250 MB |
| PNG in seven rounds (interlaced) | 3.5 s, 245 MB | 4.7 s, 245 MB | 5.9 s, 255 MB |
| The same, 16 bits and see-through | 4.2 s, 527 MB | 8.1 s, 528 MB | 6.3 s, 504 MB |
| GIF that stands still | 3.2 s, 285 MB | 3.7 s, 285 MB | 5.3 s, 280 MB |
| WebP, exact | 3.3 s, 413 MB | 4.2 s, 413 MB | 7.4 s, 358 MB |
| WebP, exact and see-through | 3.3 s, 288 MB | 5.2 s, 288 MB | 3.9 s, 283 MB |
| WebP photo | 5.7 s, 315 MB | 15.2 s, 318 MB | 7.6 s, 255 MB |
| WebP photo, see-through | 12.1 s, 536 MB | 16.1 s, 536 MB | 8.4 s, 568 MB |
| GIF film, two pictures | 4.8 s, 536 MB | 10.1 s, 536 MB | 5.9 s, 610 MB |
| PNG film, two pictures | 10.0 s, 536 MB | 10.6 s, 536 MB | 6.3 s, 541 MB |
| WebP film, two pictures | 8.4 s, 536 MB | 17.8 s, 536 MB | 9.7 s, 668 MB |

- **Measured again with a program for each picture:** all twenty of these files were done with 512 MB and 4 processors, in 2.3 to 10.3 seconds each on a busy computer. The front page answered within 101 ms all the time. With 290 MB, four of them were too much. Each cost its own program and got a friendly answer, and the site went on.
- **A quarter of a processor** needs up to 50 seconds for one file, and a very slow disk (40 MB a second) up to 40. So a server that is slower than that can stop the heaviest films.
- **The memory is given back** after each picture, because its program ends. The server gives back what it held of the file as well, which the system's C library doesn't do by itself. *Measured in a container* with ten photos of 18 MB, one after the other: the server went from 9 to 11 MB. Before, it kept 38.
- **The time depends on what else the computer does.** The same photo took 1.4 s in an earlier round. A small server is slower than this computer.
- **The photo is made by a program,** with noise and detail like a real one. `cargo run --release -p componentor-pictures --example measure -- <folder>` measures your own.

### Step 2: the library

- **Three parts.** The core's `Library` decides who may do what, and writes everything. The server's `media` receives files and gives them out. The screens are in the dashboard, and use the API, which people's own programs will get in step 4.
- **What a file goes through:** the person's right is asked for, a key is written down as "not used yet", the original is written as it arrives, it waits for its turn, the copies are made and written, and last the picture is saved. It can stop anywhere. What it leaves is found by its key, and removed at once or by the clean-up.
- **Nobody can keep others from uploading.** The third security review found that two people with slow connections could take all places for an hour. Now there are only limits for each person: 10 files on their way, and 4 for all their AI tools. The dashboard sends three at once, and keeps the rest in the browser. A file stands in line only when all of it is here. One is in the works at a time. Whoever has waited longest since their last turn is next, so one photo goes before the second of somebody with ten. Somebody new gets in just before the one who had the last turn, and coming back gives nobody more turns. While a file waits it's on the disk, not in the memory. A form without scripts counts as four files.
- **A long line costs nothing.** The order is worked out once when it changes, and only the next one is woken. Before, each file in line worked it out for itself. *Measured with 500 small pictures from 125 people at once,* in a container with 512 MB and 4 processors, on a busy computer: before, it took 336 seconds, and one of twenty visits to the front page took longer than 230 ms, the slowest 15 seconds. Now it takes 209 seconds, the same one is 2.3 ms, and the slowest was 0.4 seconds.
- **Files can't fill the disk.** A file has room set aside for what has arrived and the next 2 MB, and room for the copies when it's its turn. One person's files can take a quarter of the room, and one file is always allowed. A tenth of the disk is always left for the rest of the site, but at least 100 MB and at most 500. When there's no room, the person is asked to try again in ten minutes, before anything is sent. It's asked again while a file arrives, because others write to the disk too. *Tried on a disk of 900 MB* with 52 files of 20 MB at once. Before, the disk was full, and 16 of them got an error of the server. Now 21 are saved, 31 are asked to try again, none gets an error, and 376 MB are free afterwards.
  - *Changed after the review of 25 December.* Before, each file had twice its announced size set aside before anything had arrived, so a few slow connections could keep everybody out. *Tried again on a disk with 890 MB free:* 8 people had 32 slow connections open, each with 25 MB announced. They took 3 MB, and others uploaded their photos as usual.
  - *A form without scripts* says only how large all of it is. So each of its files counts with what has arrived of it.
  - *A file that is refused while it arrives* is read to its end first, for at most a minute. Otherwise the connection would break, and the person wouldn't read why. *Tried with 50 files at once* on a disk with too little room: before, 3 to 6 of them got a broken connection, and now none.
- **A form writes each file once,** straight to where the pictures are. Before, it was written to a folder of its own first.
- **How slow a connection can be.** We wait for 45 seconds, and each 2 KB that arrive give back one of them. *Why:* the slowest phone connections still in use (GPRS) do twice that, so they can take as long as they need, and be gone for 45 seconds in a tunnel. Whoever sends next to nothing is stopped within a minute. *Tried with real connections:* a photo of 1.6 MB came through at 3 KB a second, which took nine minutes. Three others at 270 bytes a second were stopped after 53 seconds, and a photo of 50 million pixels that was sent beside them was done in 4.4 seconds.
- **A person can upload 10 GB a day.** What is refused or stops halfway counts too. An upload may begin while there is anything left, so the last ones can go a little over.
- **A picture that is too large is made smaller in the browser,** in the library, in the editor and when a file is replaced. It's sent then, and the person reads that it was done and which size it has now. It keeps how it's turned and what can be seen through, and goes by what is in the file, not by its name. Whatever moves, or can't be read well enough to know that it doesn't, is left as it is, and the person is told what to do instead. Without scripts, and for AI tools, a friendly sentence says how to make it fit.
- **The clean-up runs every hour,** not every night, so that less is left behind for less time. Several copies of the server can run it at the same moment.
- **An S3 storage can keep parts of a file** when the server stops in the middle of sending it. We can't see them, so set the storage to remove unfinished uploads after a few days.
- **The same file twice is found by its content** (SHA-256). Pictures in the trash don't count, so whoever uploads one again gets a new picture.
- **To replace a picture with a file that it had before** brings that one back.
- **Who can do what, in more detail:** "their own" is what they uploaded. Deleting for good is only possible from the trash. What AI tools may do is under step 4. When a user is removed, their pictures stay.
- **Two people who describe the same picture** only get in each other's way when they change the same text. Then the second one is told, and nothing is lost.
- **While a picture is in the trash, its address answers as one that never was.** People who work here see it at another address. Browsers that have shown it can keep their copy for a year, also after it's deleted for good.
- **A blocked drawing says what was found,** and shows the line, in the person's language. AI tools are told what and where, but not the line itself, because it could hold instructions.
- **Everything works without scripts,** with plain forms. A form takes four of the largest files at a time.
- **The event log** has what is done with pictures under "Content".
- **Which pages use a picture** is shown. Pages write it from step 3.
- **Not built yet:** the command that moves files from one storage to the other (Decision 17), and tests with HEIC photos from real phones (Decision 10).

### Step 3: pictures in pages

- **The page format has a new element, `core/picture`,** with the picture, its description or "only decoration", a caption and a width. The format's number is the same as before. A server that doesn't know the element keeps it as it is, like any unknown one.
- **The main picture is a field** named `main_picture` of the type `image`. Posts and pages have it from the start, and any other type gets it by defining a field with that name. Other fields of the type `image` are shown at the side of the page.
- **What a page uses is written in the same change as the page,** for the version people work on and for the one that visitors see.
- **A page can only get a picture that exists,** and only from someone who may use pictures. One in the trash can be used: visitors see an empty place of the same shape until it's restored. One that is deleted for good leaves nothing, and is gone from the page the next time it's published.
- **An upload that isn't done is only on the screen.** The page gets the picture when the site has it, as if it had been there from the start, so one undo takes it away. Publishing waits for uploads, and stops at one that failed.
- **A file that replaces a picture keeps the description,** because it's often the same thing, only better. Another picture from the library brings its own.
- **Pictures stand between paragraphs, lists and quotes,** not inside them.
- **With the keyboard,** the arrows go to a picture next to the cursor, Enter goes to its tools, and Escape goes back.
- **The tools of a picture are never where somebody has just pressed it:** they're at its top, or else right under the place that was pressed. *Why:* the second press of a double one could take the picture away. **Chosen while building, and not seen by the founder yet.**
- **Pasting from another site** leaves its pictures out and says how many. No address is asked for them.
- **Visitors** choose among the sizes by themselves. Only the main picture, or the first one, is fetched at once. A moving picture has a button that stops it, made of a checkbox, so it needs no script. In lists, nothing moves.
- **When a page is shared,** others get a photo of at most 1280 pixels. Most programs can't show drawings there, so a page with a drawing as its main picture is shared without one.

### Step 4: AI tools

- **Six new tools:** `find_pictures`, `get_picture`, `change_picture`, `upload_picture`, `get_upload_address` and `trash_picture`, which also restores. Putting a picture in a page, or making it the main one, is done with `create_content` and `edit_content`. `list_changes` and `undo_changes` take pictures too.
- **To look at one, a tool gets a copy** of at most 1,000 pixels on its longest side where there is one, otherwise the smallest, and never more than 1 MiB. Never the original, which may say where a photo was taken. A drawing of up to 20 KB comes as its code.
- **A new permission, "Upload pictures",** is off from the start, also for the connections that exist already. To describe a picture, a tool needs the permission to write. The person behind it must be allowed to do the same thing.
- **A picture that visitors see is like a published page.** To trash or restore one, the tool must also be allowed to publish, and the site must allow that. This is checked again when it's written, in case a page is published just then.
- **A tool restores only what it put in the trash itself.** What a person threw away stays there until a person takes it back.
- **A tool can't replace a picture's file.** It would change published pages without a draft. It can upload a new one and put that in the draft.
- **Descriptions from the library aren't put in pages by themselves.** The tool sends one with the picture, in the page's language. The reminder before publishing finds those that are missing.
- **A file in the call** can be 2 MiB. A drawing can also be sent as SVG code, with the same limit and the same checks.
- **An upload address** works for 10 minutes and one file, also when the file is refused. A connection can have 20 of them unused. Only a hash of each is saved, and they end with the connection. Whether the connection may upload is asked again when the file comes.
- **A picture from the web** must be at an `https` address with a name, on the usual port. The name is looked up once, only the public answers are used, and the visit goes to exactly those. All of it is done again after each of at most 3 redirects. It takes 30 seconds at most in all, and a person's tools can fetch 60 an hour. Whatever goes wrong with the fetching, the tool gets the same answer, so it can't find out what is on the server's own network. How long the answer takes isn't hidden.
- **Limits of their own:** all the tools of a person together can upload 1 GB a day and four files at once. So they can't use up what the person has.
- **What a tool did can be undone,** by itself or by a person: the texts of a picture, and moving it to the trash. An upload is undone by moving it to the trash. For its own upload, a tool needs only the permission to upload, as long as nobody else has changed the picture or worked on an entry that uses it since. If visitors see it, the tool must also be allowed to publish. Bringing it back takes the permission for the trash. If somebody has changed the same text since, nothing is overwritten.
- **People see it** on the picture's page, where it says which tool uploaded it or wrote about it, and for whom, with a button to undo the last. The event log has it as well. The grid of the library doesn't show it.
- **What someone takes away counts at once.** A file takes its time to arrive, so the connection and its permissions are read again right before the picture is saved. If the tool may not upload any more, nothing is saved, and its files are deleted.
- **"Undo the whole session" is about one page.** It leaves the library as it is.
- **What is written in pictures is content.** Every answer with a picture says so, and so do the instructions that tools get when they connect.
- **The API** had all its operations from step 2 (Decision 27). A connection may use it for what its permissions allow.
- **Not tried yet:** a real AI tool, and a real address on the web. The tests play the web themselves, without TLS.
