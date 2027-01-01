.PHONY: release windows deb rpm appimage clean

release:
	cargo build --release

windows: release
	ISCC installer/windows/InnoSetup.iss

deb: release
	./installer/linux/build-deb.sh

rpm: release
	./installer/linux/build-rpm.sh

appimage: release
	./installer/linux/build-appimage.sh

clean:
	cargo clean
	rm -rf build dist
