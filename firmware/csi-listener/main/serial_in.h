#pragma once

// Reads command lines from the PC on the USB-Serial/JTAG port and hands them to
// commands_handle() as trusted (USB) commands. Starts its own task.
void serial_in_start(void);
