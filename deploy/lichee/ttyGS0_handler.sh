#!/bin/sh
# Login program of the USB console (getty -L ttyGS0 ... -l this file, see the
# acm:: line in /etc/inittab). getty has already read the user name and passes
# it as $1. The session must end in login, which asks for the password; this
# script never starts a shell itself and sources nothing before login.
exec /bin/login -- "$1"
