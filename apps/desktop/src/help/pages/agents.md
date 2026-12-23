# Build with an AI agent

Claude and other AI apps can work in the project that is open, while you watch and go on yourself. They connect over MCP, the
Model Context Protocol, which many AI apps know. The app has to run on this computer.

1. Open [AI agents](dialog:agents), in the File menu, and tick **Let AI agents change the open project**.
2. For Claude Desktop, Cursor and most other apps, press **Copy** and add the text to the MCP settings of the app. In Claude Desktop, open
   Settings, then Developer, then Edit Config. If there are other servers in the file, add only the part with "hertz" to them.
3. For Claude Code, copy the command and run it in a terminal while Hertz is open.
4. For Opencode, copy its text into `opencode.json` in the folder `.config/opencode` of your user folder. Make the file if it is not
   there. If it already has a part called "mcp", add only the part with "hertz" to it.
5. Start the app again, and ask it for something, such as "Look at my show in Hertz and make six calm scenes in blue and purple, with a
   Touch page for them".

You connect an app only once. After that, open Hertz and leave the switch on.

> Lights that play a scene change at once when an agent changes that scene. Turn the switch off before a show.

## What agents can do

- Look at your lights and where they stand, and at everything in the project.
- Make and change groups, palettes, presets, scenes, effects, Touch pages and timelines.
- Use [Autoscript](help:autoscript) to make many looks at once.
- Add lights from the library, name them and place them on the stage view.
- Delete things. Most apps ask you first.

## What they cannot do

- Start scenes, turn lights on, or save the project. Those are for you.
- Turn lasers on, change their limits, remove them or move them to other addresses.
- Make anything that flashes faster than **Fastest strobe** in the same window. It starts at 4 flashes a second.
- Use the strobe channel of a light, because nobody knows how fast it is.

## Take it back

Each change by an agent is one step for **Undo**. Hertz also makes a backup before an agent starts, under
**File > Restore a backup**. The status bar shows the last change while agents are let in, and **What agents did** has the list.

The AI app sends what it reads about your project to the company behind it, as it does with anything else you give it. Hertz itself
sends nothing. The command for Claude Code holds a key to your project, so do not share it.
