# Protocol decoding

[Manual](../README.md) › Protocol decoding

Chips, sensors and vehicles talk to each other with serial signals. A decoder reads
those signals and writes the bytes and events on the screen, so you can see **what** is
being said while the scope shows **how** the signal looks. If a link does not work,
this tells you whether the data is wrong or the signal.

- [Using the decoder](#using-the-decoder)
- [UART](#uart) · [I2C](#i2c) · [SPI](#spi) · [CAN and CAN FD](#can-and-can-fd) ·
  [LIN](#lin) · [1-Wire](#1-wire) · [K-line](#k-line) · [Smartcard](#smartcard) ·
  [USB](#usb) · [Infrared](#infrared-remote-controls) ·
  [Magnetic stripe](#magnetic-stripe) · [PN532](#pn532-frames)
- [One-wire links read from both ends](#one-wire-links-read-from-both-ends)
- [Saving the results](#saving-the-results)

Where a decoder reads two lines, each has its own choice of channel, so on a scope with
four channels any two can be used. Giving one line the other's channel swaps the two.

## Using the decoder

![An I2C transfer read by the decoder: clock on CH1, data on CH2, with start, address, bytes, acknowledges, stop and the logic trace](../images/decoding.png)

1. Connect the probes and join the scope's ground to the circuit's ground.
2. Open **Serial decode** with the **01/10** button in the screen's top left corner, switch
   **Decode** on and choose the protocol from the drop-down. This is the one place where the protocol is picked: the
   software trigger and the search go by it.
3. Set the channels and the protocol's settings.
4. Choose a timebase at which a whole message fits on screen, with several samples to
   each bit.
5. Trigger on the start of a message (Normal or Single mode helps), then **Stop** to
   read at leisure.

Results are boxed on the screen. **List** opens everything decoded with its time.

**Only what is on screen is decoded**, and a message cut off at an edge may not be read.
The capture is 5000 samples across the screen, so a very long message at a high bit rate
may not fit.

### Thresholds

The decoder turns the voltage into ones and zeros with a **threshold** per channel.
**Auto** puts it half way between the signal's two levels: the two
voltages it rests at most. A level counts once the signal stays there for three samples,
so a tall spike does not move the threshold. Where short pulses are all there is, it lies
half way between the lowest and highest sample. **Manual** lets you set the level and the
**hysteresis**, the distance the signal must go past the level before it counts as
changed, which keeps noise from making extra edges. **Show logic trace** draws what the
decoder sees, with the thresholds as dashed lines: look at it first when results are
wrong.

**Labels** says how the boxes on the trace show a byte: **Hex**, **Text** (the
character; `\r`, `\n`, and `\xA5` for one that is not printable) or **Both** (the
default). With both, UART and SPI boxes show the character below the hex, the others
(I2C, CAN, LIN, 1-Wire and the like, whose second line holds the acknowledge or a note)
`41 A` on one line. Bytes that are not characters stay in hex. The list and the CSV
always have both columns.

## UART

!["Hello!" at 9600 baud, 8N1, from the test generator.](../images/decode-uart.png)

Plain asynchronous serial, as on a microcontroller's serial port or RS-232.

| Setting | Choices |
| --- | --- |
| Channel | One channel, **Both** (two lines in the same format, such as send and receive) or [**One wire**](#one-wire-links-read-from-both-ends) |
| First and second line, or end | The two channels of **Both** and **One wire** |
| Baud rate | Automatic or a fixed rate |
| Data bits | 5 to 9 |
| Parity | None, even, odd |
| Stop bits | 1 or 2 |
| Bit order | LSB first (usual) or MSB first |
| Idle level | **High** for logic-level serial, **Low** for RS-232 levels |
| Read as | **Bytes**, or the [messages](#messages-modbus-nmea-at-midi) of a protocol on top of them |

If the text is garbled: set the baud rate by hand, and check the idle level. Parity and
framing errors are marked.

### Messages: Modbus, NMEA, AT, MIDI

"Read as" reads the characters as the messages of a protocol. The byte boxes stay, and a
row of message boxes appears above them (long texts are cut short with "…"). The **List**
then switches between **Messages**, with all their content, and **Bytes**; "Save CSV…"
saves what is shown.

![A Modbus RTU request read as a message: address, function, registers, CRC ok.](../images/decode-modbus.png)

![An NMEA 0183 sentence read as a message, its fields named.](../images/decode-nmea.png)

![Three MIDI messages: two notes and a volume controller, at 31250 baud.](../images/decode-midi.png)

| Read as | What is shown | Checked |
| --- | --- | --- |
| Modbus RTU | Address (#17), function, register or coil numbers and values, exceptions by name. A frame ends where the line rests for 2.5 characters or more | CRC |
| Modbus ASCII | The same, from `:` to the line end | LRC |
| NMEA 0183 | Each sentence with its fields named for GGA, RMC, GLL, VTG, GSA, GSV, ZDA, HDT and DBT; other sentences with their fields as they are | Checksum |
| AT commands | Each line as a command, result (an error result is marked), report (`+…`) or text | |
| MIDI | Note on and off by name (C4 is middle C), controllers, program, pitch bend, system exclusive, clock and the other system messages; running status is followed | |

Choosing MIDI sets 31250 baud, 8N1. A request and its answer in Modbus are told apart by
their lengths. A message cut off by the edge of the record is marked as wrong or left
out. With **Both** or **One wire**, each side is read by itself.

## I2C

![An I2C write to address 50: 00, A5, FF.](../images/decode-i2c-bus.png)

A two-wire bus for sensors and small chips. Choose the channel of the clock (**SCL**) and
of the data (**SDA**). The decoder shows start, repeated start and stop, the 7-bit
address with read or write, data bytes, and whether each was acknowledged. A "nak" at
the address means nothing answered at that address.

It reads from the first start condition on screen; bytes before it cannot be told apart.

## SPI

![Three SPI words (A5, 3C, 0F) at 100 kHz: clock on CH1, data on CH2.](../images/decode-spi.png)

A clocked serial link. Both channels are used, for the clock and one data line, so there
is no chip select and no second data line.

| Setting | Meaning |
| --- | --- |
| Clock, data | Which channels carry them |
| Read on | Rising suits SPI modes 0 and 3, falling modes 1 and 2 |
| Bit order | MSB first (usual) or LSB first |
| Word length | 4 to 32 bits |
| Pause | A word ends where the clock rests longer than this. **Auto** uses 1.5 clock periods |

Without pauses between words the bits are simply counted off, so put the **start** of a
burst on screen. A word with too few clock pulses is marked in red.

## CAN and CAN FD

![A classic CAN frame at 250 kbit/s: identifier 123, data DE AD BE EF, CRC and acknowledge.](../images/decode-can.png)

The bus of cars and machines. One channel is enough.

| Setting | Meaning |
| --- | --- |
| Bit rate | Found automatically or set; for FD, the rate at the start and end of a frame |
| FD data rate | The faster rate of an FD frame's data; "Automatic" tries the usual pairs and takes one with a good check sum |
| Read at | Where in each bit it is sampled (the sample point), separately for FD data |
| Dominant | **Low** for a transceiver's receive pin, or CAN_L with a hand-set threshold between its two levels; **High** for CAN_H |

Shown: 11 and 29 bit identifiers, remote frames, length, data, stuff bits, check sum and
acknowledge; for FD also the rate switch, up to 64 bytes, the stuff count and the 17 or
21 bit check sum. A frame nobody acknowledged is marked.

A frame is read when the line has rested for six bit times before it, on screen. CAN FD
was checked on a recorded capture of a real bus, not yet captured with this scope.

## LIN

![A LIN frame: break, sync, identifier 23, three data bytes and the checksum.](../images/decode-lin.png)

A cheap one-wire vehicle bus. Shown: the break, the sync byte (which gives the bit
rate), the identifier with its parity, the data, and whether the check sum is the
enhanced or the classic one.

A frame begins at a break of at least 10.5 bit times followed by the sync byte 0x55. The
last byte of a response counts as its check sum, so have the **whole** response on
screen; one cut off by the edge of the screen is marked "cut short".

## 1-Wire

![A 1-Wire reset and presence pulse, then Skip ROM (CC) and Convert T (44).](../images/decode-onewire.png)

The bus of temperature sensors such as the DS18B20. Shown: reset and presence, ROM
commands, the ROM code with its check sum, and data.

It reads from the first reset on screen, and needs samples at least every 5 µs
(1 ms/div or faster). After "search ROM" the time slots are only counted. Overdrive
speed is not decoded.

## K-line

Vehicle diagnostics: ISO 14230 (KWP2000) messages and OBD over ISO 9141-2, from 8N1
serial at 10400 baud unless set otherwise. Each message shows its format byte,
addresses, length, service (with the name of the common ones, replies and refusals) and
checksum. A pause of more than 20 ms ends a message. The 5 baud initialisation itself is
not read; its answer (sync and key bytes) is. Choose **Both ends** to see which side
sent what.

![A K-line request and its reply, each message with its format byte, addresses, service and checksum.](../images/decode-kline.png)

> The K-line runs at the vehicle's battery voltage (12 or 24 V): use a ×10 probe.
> Connect the scope's ground only to the vehicle's ground.

## Smartcard

Reads the I/O line of a contact card (ISO 7816-3) from before the card's answer to
reset: both bit conventions, the fields of the answer, a PPS exchange and the change of
bit rate after it (or at once for a card in specific mode), parity and refused
characters, and the first five bytes of commands. The bit rate comes from the card's
first character.

![A card's answer to reset (ATR), a PPS exchange and the first bytes of a command.](../images/decode-smartcard.png)

The whole session must fit on the screen at a timebase that still gives four samples to
a bit at the fastest rate. With a 5000-sample record, that means short sessions only.

## USB

Full speed (12 Mbit/s) and low speed (1.5 Mbit/s), from **D+** on one channel and **D−**
on the other: packet kind, address and endpoint, frame number, data and check sums.

![Low speed USB: a SETUP token, the DATA0 packet with its CRC, and the handshake, from D+ and D-.](../images/decode-usb.png)

At 100 MS/s there are 8 samples to a full speed bit and the record holds 50 µs: enough
for tokens, handshakes and data packets up to about 40 bytes, not a whole 64 byte
packet with its token. Use ×10 probes with short ground leads, at 500 ns/div to
5 µs/div; a trigger on D+ catches whichever packet comes. Full speed was checked on a
recorded capture of a real bus, not yet on this scope; low speed was tried with the
test generator.

## Infrared remote controls

Reads NEC (with its repeat), Samsung, Sony and RC-5 codes from a receiver module's
output or from the signal that drives the sending diode (a carrier is taken out).
10 ms/div shows a whole frame. Buttons are named for the small 21-key remote of
electronics kits (NEC address 0), for Samsung and Sony televisions and for the RC-5
television commands.

![An NEC frame: address 00, command 45, and its check byte.](../images/decode-infrared.png)

## Magnetic stripe

Reads one track of a card: track 1 or tracks 2 and 3, swiped in either direction, with
parity and the check character. The input is a **Logic signal** (the output of a head
amplifier) or the **Read head** itself, whose peaks are the changes of the magnetic
field. Use roll mode, or a slow timebase with Single, so that a whole swipe is on
screen. Checked on recordings of real cards and with the test generator, not yet with a
head on this scope.

![One swipe of track 2: the start character, the digits and the check character.](../images/decode-magstripe.png)

## Quadrature encoder

The two lines of a rotary or linear encoder. Choose the channels of **Line A** and **Line B**. Every edge of either line is one count, four to a period, and going forward
means that A changes before B. A box covers each stretch in one direction, with its
counts and its speed in counts a second. The status line gives the count of what is on
screen (forward less back), the last direction and speed and, with **Pulses per turn**
(of one line) filled in, rpm. The count starts anew with each capture: what happens
between captures is not seen. "missed" means both lines changed between two samples:
choose a faster timebase.

![Twelve counts forward, then two back, with the speed.](../images/decode-quadrature.png)

## PS/2

A keyboard or mouse and its computer. Choose the **Clock** and **Data** channels.
Each byte is shown with its parity checked. Bytes from the device are named as keys of
scan code set 2 ("A down", "Up up") and as the usual answers; bytes from the computer
(it first holds the clock low) are marked **host** and named as commands. A mouse's
movement bytes are given as they are.

![Three PS/2 frames: key A down, release, A up. The lines rest high, so the picture was taken with both channels inverted.](../images/decode-ps2.png)

## Wiegand

A card reader's two lines, resting high, with a low pulse on **D0** for a zero and on
D1 for a one. Messages of 26 and 34 bits are shown as **facility** and **card** number
(decimal) with their parity checked; other lengths as their bits. A message needs 20 to
70 ms: choose a timebase that holds it, such as 10 ms/div, and Normal or Single.

![A 26 bit message: facility 18, card 34567, parity ok. Both channels inverted, as the lines rest high.](../images/decode-wiegand.png)

## PN532 frames

With **Read as PN532 frames** on, the bytes read by the UART, I2C or SPI decoder are
shown as the frames of the PN532 NFC chip: ACK and NACK, direction, command and reply
names, data and check sum. Over SPI set the bit order to LSB first.

## One-wire links read from both ends

With one wire for both directions (K-line, LIN, many sensor and servo buses) the program
can tell **who sent what**:

1. Put a resistor of a few hundred ohms, or two diodes against each other, in the line
   between the two sides.
2. Connect one channel to one side and another to the other (**First end**, **Second end**).
3. Choose **One wire** among the UART channels, or **Both ends** for K-line.

The side that pulls the line low goes lower than the other. The threshold under the first end’s channel
says when the line counts as low; it must lie above the level of the side that does not
send. Stretches that neither side holds clearly lower are counted and left out.

Tried only with two separate signals from the test generator, not yet with such a wire.

## Saving the results

![The decoded list beside the screen; Copy and Save CSV… take it elsewhere.](../images/decode-list.png)

**List** → **Save CSV…** writes one line per result, in time order. Times are in seconds
from the trigger point.

| Protocol | Columns | Last column |
| --- | --- | --- |
| UART | `start_s,end_s,channel,hex,decimal,text,error` | empty, `framing` or `parity` |
| I2C | `start_s,end_s,event,hex,decimal,text,ack` | `ack`, `nak`, or empty |
| SPI | `start_s,end_s,channel,bits,hex,decimal,text,error` | empty or `short` |
| CAN, LIN, 1-Wire | `start_s,end_s,field,hex,decimal,text,note,error` | empty or `error` |

I2C events are `start`, `restart`, `write to` and `read from` (with the 7-bit address),
`data`, `broken` (a byte cut short) and `stop`. A 10-bit address shows as an address
0x78 to 0x7B followed by a data byte.

To keep only captures that contain a certain byte or identifier, use a
[protocol software trigger](triggers.md#software-triggers).
To find them in what is kept already, [search decoded frames](history-testing.md#decoded-frames).
