idf_component_register(
    SRCS "main.c" "csi_capture.c" "link_table.c" "serial_out.c" "display.c" "status_led.c" "names.c"
         "serial_in.c" "commands.c" "settings.c" "net.c" "health.c"
    INCLUDE_DIRS "."
    REQUIRES esp_wifi esp_event nvs_flash esp_lcd esp_driver_spi esp_driver_gpio
             esp_driver_rmt esp_driver_usb_serial_jtag esp_timer
             esp_netif lwip esp_http_server app_update esp_app_format esp_driver_tsens bootloader_support spi_flash esp_hw_support
)
