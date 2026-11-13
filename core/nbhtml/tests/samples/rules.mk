# Shared build rules, included from each component's Makefile.
CC      ?= cc
CFLAGS  += -std=c11 -Wall -Wextra -O2
LDLIBS  += -lm
BUILD   := build
SRCS    := $(wildcard src/*.c)
OBJS    := $(SRCS:src/%.c=$(BUILD)/%.o)
DEPS    := $(OBJS:.o=.d)

.PHONY: all clean test

all: $(BUILD)/$(NAME)

$(BUILD)/$(NAME): $(OBJS)
	$(CC) $(LDFLAGS) -o $@ $^ $(LDLIBS)

$(BUILD)/%.o: src/%.c | $(BUILD)
	$(CC) $(CFLAGS) -MMD -MP -c -o $@ $<

$(BUILD):
	@mkdir -p $@

test: all
	@for t in tests/*.sh; do echo "== $$t"; sh $$t || exit 1; done

clean:
	$(RM) -r $(BUILD)

-include $(DEPS)

ifdef DEBUG
  CFLAGS += -O0 -g3
endif
