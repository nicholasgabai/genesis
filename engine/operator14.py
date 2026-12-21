"""P14 controller over G13 receipts. Only the separately retained head authorizes restore."""
from state import *
from copy import deepcopy
import re,fcntl
