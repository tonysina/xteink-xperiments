# Host simulator and unit tests (macOS clang, no ESP-IDF). Run from this directory.
CFLAGS += -std=c11 -D_DEFAULT_SOURCE -Wall -Wextra -O1 -g -I../main -I../components/freeink-x3/include
APP = ../main/app.c ../main/metrics.c fake_platform.c

X3 = ../components/freeink-x3
EPD = test_epdbus.cpp $(X3)/native/EpdBus.cpp $(X3)/vendor/FreeInkDisplay/src/driver/Uc8253X3Driver.cpp \
      $(X3)/vendor/FreeInkDisplay/src/driver/Uc8279Driver.cpp

all: build/sim build/test_app build/test_epdbus
build/sim: sim_main.c $(APP) ../main/app.h ../main/metrics.h ../main/font5x7.h | build
	$(CC) $(CFLAGS) -o $@ sim_main.c $(APP)
build/test_app: test_app.c $(APP) ../main/app.h ../main/metrics.h | build
	$(CC) $(CFLAGS) -fsanitize=address,undefined -o $@ test_app.c $(APP)
# EpdBus + vendored drivers against the recording IDF fake; -I order makes "../bus/EpdBus.h" resolve to native/bus.
build/test_epdbus: $(EPD) $(X3)/native/bus/EpdBus.h $(wildcard idf_fake/*.h idf_fake/*/*.h) | build
	$(CXX) -std=c++17 -Wall -Wextra -Wno-unused-parameter -O1 -g -fsanitize=address,undefined -Iidf_fake -I$(X3)/native \
	  -I$(X3)/native/compat -I$(X3)/include -o $@ $(EPD)
build:
	mkdir -p build
test: build/test_app build/test_epdbus
	cd .. && host/build/test_app && host/build/test_epdbus
e2e: build/sim
	./e2e.sh
clean:
	rm -rf build
.PHONY: all test e2e clean
