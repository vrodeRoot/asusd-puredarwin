// Only these two packets must be 17 bytes
pub const AURA_LAPTOP_LED_APPLY: [u8; 17] = [
    0x5d, 0xb4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
pub const AURA_LAPTOP_LED_SET: [u8; 17] = [
    0x5d, 0xb5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aura_apply_and_set_packets() {
        assert_eq!(AURA_LAPTOP_LED_APPLY.len(), 17);
        assert_eq!(&AURA_LAPTOP_LED_APPLY[..2], &[0x5d, 0xb4]);
        assert_eq!(AURA_LAPTOP_LED_SET.len(), 17);
        assert_eq!(&AURA_LAPTOP_LED_SET[..2], &[0x5d, 0xb5]);
    }
}
