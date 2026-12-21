# Cartridge Shelf OS: sourced by ROCKNIX's initramfs `init` (busybox sh) in its mount_storage step,
# after the read-only SYSTEM squashfs is mounted at /sysroot.
# 1. mount the STORAGE partition at /storage, as ROCKNIX does;
# 2. put a writable overlay over the system: changes (settings, saves, the home folder) are kept in
#    /storage/.root, the SYSTEM file itself is never written. Updating = replacing SYSTEM.
# Factory reset: create an empty file called "reset-system" on the card's CARTRIDGE (FAT) partition.

mount_part "$disk" "/storage" "rw,noatime"

if [ -f /flash/reset-system ]; then
  rm -rf /storage/.root
  mount -o remount,rw /flash && rm -f /flash/reset-system && mount -o remount,ro /flash
fi

mkdir -p /storage/.root/upper /storage/.root/work /.system
if mount --move /sysroot /.system; then
  if ! mount -t overlay overlay -o lowerdir=/.system,upperdir=/storage/.root/upper,workdir=/storage/.root/work /sysroot; then
    # overlay failed: boot the plain read-only system rather than not at all
    mount --move /.system /sysroot
  fi
fi
