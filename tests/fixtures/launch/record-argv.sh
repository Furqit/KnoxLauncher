#!/bin/sh
{
  printf 'cwd=%s\n' "$PWD"
  for arg in "$@"; do
    printf 'arg=%s\n' "$arg"
  done
} > '@CAPTURE@'
