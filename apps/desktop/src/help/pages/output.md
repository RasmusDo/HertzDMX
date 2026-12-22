# Connect your lights

Hertz sends DMX over the network to a device with Art-Net or sACN, and that device sends it on to your lights. USB DMX cables do
not work yet. Open [DMX output](dialog:output) in the row of tools, or press the status at the bottom left of the window.

> The output has been tested by receiving it on a computer, but not yet with real lights.

## Art-Net

1. Connect the device and the computer to the same network.
2. Set the device to receive Art-Net and send DMX. On a PKNIGHT CR011R that is the "Artnet -> dmx" mode in its menu.
3. Read the IP address, subnet and universe from the device. Your computer needs an address in the same range.
4. In DMX output, type the **Device IP address** and the **Art-Net universe**, and press **Save**. Art-Net counts universes from
   0. If the device has a subnet setting, the number is subnet x 16 + universe.

## sACN

1. Connect the device and the computer to the same network, and set the device to an sACN universe. sACN counts from 1.
2. In DMX output, change **Protocol** to sACN, type the same **sACN universe** and press **Save**.

If one of your networks is slow, such as Wi-Fi, choose the right one under **Send to**. **One device** sends to a single IP
address, for networks that do not pass on multicast.

## More than one universe

**Show universe** is the universe in Hertz that an output sends. Type how many you need next to **Add universe** and press it.
The new ones go on from the last one in the list.

## What the status says

Each output has its status below it. With Art-Net it warns when the device does not answer or is set to another universe. sACN
devices do not answer, so there it only says that Hertz is sending. The same status stands at the bottom left of the window.
Green means that Hertz is sending, which does not always prove that the device receives it.

If Windows asks whether Hertz may use the network, allow it. On a Mac, allow Hertz in the settings of the Mac, under Privacy &
Security and then Local Network.

These settings stay on this computer and are not part of the show.
