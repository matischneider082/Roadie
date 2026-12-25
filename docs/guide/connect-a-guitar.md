# Connect a guitar

Plug it in and play. Roadie finds the guitar by itself, and the first sound is Velvet Room, a soft electric piano.

## Jamstik Core

1. Plug the USB-C cable into the guitar and the computer. There is nothing to install, and the cable powers the guitar.
2. Set the switch on the guitar to **III**.
3. Play.

Above the neck on the screen a small light comes on beside "Jamstik". After a few notes it also says how the switch is set: "Jamstik, mode III". Tap these words to open the guitar panel. In Arrange and Mix they stand at the bottom left, if there is room.

![The guitar panel with its four pages. The first one shows a line for each string that swings when you play, and the guitar's switch with its three positions](../../site/pictures/guitar.webp)

### What the switch does

| Position | What it does |
|---|---|
| **III** | Best for playing. Each string bends by itself, as far as you like, and the sound follows how a note swells and fades. |
| II | Each string by itself, with bends of up to two frets. |
| I | All strings together. A bend moves every note. |

You can change it at any time. Roadie notices.

### If it says the guitar is busy

Another program is using it. Close Jamstik Creator, LOON or any music program, and close the other version of Roadie. Then it connects by itself.

## Other MIDI guitars

Plug it in, then open the guitar panel by tapping the words with the small light above the neck. If more than one device is connected, choose yours on the first page. In the app the list is behind **Choose input**.

Roadie works out how the guitar sends its strings from the first notes. If the strings light up in the wrong order, or bends sound out of tune, set the order of the strings and the size of the bends. In the app they are called **String order** and **Bends**, on the page **Tuning and feel**. In the browser they are **String order** and **Bend range**, on the page **Other guitars**. The manual of your guitar calls the second one the pitch bend range.

Roadie is only tested with a Jamstik Core. If yours behaves oddly, [tell us](https://github.com/matischneider082/Roadie/issues): the name of the guitar and what happens is a good start.

## Keyboards

A MIDI keyboard should work as well, although Roadie is only tested with a Jamstik Core. Choose it as the input and set the switch in the guitar panel to **I**.

## No MIDI guitar

- **An electric guitar.** In the app you can [play it through the pedalboard](real-guitar.md), with a cable and an audio input.
- **Touch or mouse.** Tap the neck at the bottom of the Play view, or change it to **Keys**. Slide along a string to bend. On the keys, where you tap sets how loud it is.
- **Computer keyboard**, in the browser version: press `N`, then `A S D F G H J K` are the white keys and `W E T Y U` the black ones. `Z` and `X` change the octave.

## Make it fit your hands

Open the guitar panel, then the page **Tuning and feel**. Where a name is different in the browser, it stands in brackets.

- **Tuning**: standard, drop D, half a step down, DADGAD, open G, or one of your own. It tells Roadie how the guitar is tuned, so that the neck on the screen is right.
- **Capo** (Transpose): moves everything you play up or down.
- **Feel** (Pick feel): Automatic learns how hard you pick and gives you the whole range from soft to loud.
- **Clean-up**: takes out notes you did not mean, such as a string that brushes your hand. If soft notes go missing, choose less.
- **Notes follow the string** (Follow how the strings ring): long notes fade the way your string does. It needs position III.
