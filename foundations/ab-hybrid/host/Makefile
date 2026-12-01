# Host simulator and unit tests (macOS clang, no ESP-IDF). Run from this directory.
CFLAGS += -std=c11 -D_DEFAULT_SOURCE -Wall -Wextra -O1 -g -I../main -I../components/freeink-x3/include
APP = ../main/app.c ../main/metrics.c fake_platform.c

all: build/sim build/test_app
build/sim: sim_main.c $(APP) ../main/app.h ../main/metrics.h ../main/font5x7.h | build
	$(CC) $(CFLAGS) -o $@ sim_main.c $(APP)
build/test_app: test_app.c $(APP) ../main/app.h ../main/metrics.h | build
	$(CC) $(CFLAGS) -fsanitize=address,undefined -o $@ test_app.c $(APP)
build:
	mkdir -p build
test: build/test_app
	cd .. && host/build/test_app
e2e: build/sim
	./e2e.sh
clean:
	rm -rf build
.PHONY: all test e2e clean
