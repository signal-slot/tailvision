#!/bin/sh
# Run by the acm:: line of /etc/inittab before the getty on the USB console.
# Returns once the port exists and /boot/usb-console asks for a login on it:
# without that file the port is the tailvision setup console, which a getty
# must not take. Waiting here also keeps init from respawning a failing getty
# until it gives up on it for five minutes at a time.
# The inittab line tests the marker once more right before it execs the
# getty (a getty respawned after the marker went away must not take the port
# from the setup console); if it is gone the line ends and init runs this
# script again, which waits for the marker.
# (A file of its own: sysvinit ignores an inittab line whose command is longer
# than 127 characters, and the loop written out in the line made it 149.)
while [ ! -e /dev/ttyGS0 ] || [ ! -e /boot/usb-console ]; do sleep 5; done
