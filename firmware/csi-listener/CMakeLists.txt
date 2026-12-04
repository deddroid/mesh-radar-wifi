cmake_minimum_required(VERSION 3.22)
# Build only the components this firmware actually links, not the whole IDF.
set(COMPONENTS main)
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
set(PROJECT_VER "0.8.1")
project(csi-listener)
