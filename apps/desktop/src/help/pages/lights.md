# Add lights

You add lights in the panel [Add fixtures](panel:add), on the right in Setup.

1. Search by name or manufacturer, and press your light in the list.
2. Choose the **Mode** that the light itself is set to. It decides how many channels the light uses, and the light does the
   wrong things if the two are not the same.
3. Type a **Name** if you want another one, and how many you have under **Amount**.
4. Leave **Address** empty to use the next free address, or type the address that the light is set to.
5. Press **Add to patch**.

With more than one light you can also leave a **Gap** between them, or tick **Continue in next universe** for when the
universe gets full. The form shows which addresses the lights get before you add them.

## If your light is not in the list

- Look at **GDTF Share** at the top of the panel. It has files from manufacturers and other users. You need a free account from
  gdtf-share.com and the internet.
- Press **Import** for a file you already have. Hertz reads .gdtf files, and .json or .zip files from the Open Fixture
  Library.
- Search for "generic" and choose one with the same channels as your light.

What you download or import stays in the library, also without the internet.

## If a light does not do what Hertz says

Manufacturers use their channels in different ways, and a file can be wrong or say too little. Hertz finds the zones of most
lights by itself. When something is still wrong, correct it once and it is right in every show after that.

1. Select the light and press **Adjust channels and zones** in [Properties](panel:properties). The button is also under a light
   that you picked in the library.
2. Tick **Test on** with the name of your light. Hertz then takes over that light until you close the window.
3. Move the sliders under **Test** to see what each channel does, and choose its **Function**.
4. For a light with zones, choose the functions of the first zone only. Type where it starts and how many zones there are, and
   press **Fill in**. **Find zones** does it for you when colors or dimmers come back several times.
5. Click a zone in the picture to light up only that one. Drag it to where it is on the light, or press **Row**, **Column**,
   **Grid** or **Ring**.
6. Press **Save**.

All lights of the same type in your show change too, and undo takes that back. The library keeps your version next to the
original. Lasers cannot be adjusted, because their limits need the channels as they are.

## Change lights later

Select one or more lights and open [Properties](panel:properties), or right-click a light and choose
**Name, address and mode**. There you can change the name, the folder, the mode and the address, and turn pan and tilt around
for a light that hangs upside down.

The [Patchlist](panel:patchlist) shows all lights in a table. Press the head of a column to sort by it. Lights with the same
folder stand together.

To delete lights, select them and press `Delete`. Undo brings them back.
