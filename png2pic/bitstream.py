"""Bit-level I/O for PIC format encoding/decoding. MSB-first ordering."""


class BitReader:
    """Read bits from a byte buffer, MSB first."""

    def __init__(self, data: bytes) -> None:
        self._data = data
        self._byte_pos = 0
        self._bit_pos = 0  # 0=MSB(bit7), 7=LSB(bit0)

    def read_bit(self) -> int:
        if self._byte_pos >= len(self._data):
            raise EOFError("BitReader: no more data")
        byte = self._data[self._byte_pos]
        bit = (byte >> (7 - self._bit_pos)) & 1
        self._bit_pos += 1
        if self._bit_pos >= 8:
            self._bit_pos = 0
            self._byte_pos += 1
        return bit

    def read_bits(self, n: int) -> int:
        result = 0
        for _ in range(n):
            result = (result << 1) | self.read_bit()
        return result

    def remaining_bits(self) -> int:
        return (len(self._data) - self._byte_pos) * 8 - self._bit_pos

    @property
    def position(self) -> tuple[int, int]:
        return (self._byte_pos, self._bit_pos)


class BitWriter:
    """Write bits to a byte buffer, MSB first."""

    def __init__(self) -> None:
        self._buffer = bytearray()
        self._current_byte = 0
        self._bit_pos = 0  # 0=MSB(bit7), 7=LSB(bit0)

    def write_bit(self, value: int) -> None:
        self._current_byte |= (value & 1) << (7 - self._bit_pos)
        self._bit_pos += 1
        if self._bit_pos >= 8:
            self._buffer.append(self._current_byte)
            self._current_byte = 0
            self._bit_pos = 0

    def write_bits(self, value: int, n: int) -> None:
        for i in range(n - 1, -1, -1):
            self.write_bit((value >> i) & 1)

    def get_bytes(self) -> bytes:
        if self._bit_pos > 0:
            return bytes(self._buffer) + bytes([self._current_byte])
        return bytes(self._buffer)

    @property
    def bit_count(self) -> int:
        return len(self._buffer) * 8 + self._bit_pos
