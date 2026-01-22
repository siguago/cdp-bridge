.PHONY: pack clean proto

# 重新生成 Rust proto 代码（修改 proto/tunnel.proto 后执行）
proto:
	../scripts/rebuild-proto.sh rust

# 打包源码（传输到其他机器构建）
# 包含 proto/ 目录，因为 build.rs 引用 ../../proto/tunnel.proto
# COPYFILE_DISABLE=1 和 --no-mac-metadata 防止 macOS 创建 ._* AppleDouble 文件
pack:
	$(eval TIMESTAMP := $(shell date +%Y%m%d-%H%M%S))
	cd .. && COPYFILE_DISABLE=1 tar --no-mac-metadata \
		--exclude='node_modules' \
		--exclude='src-tauri/target' \
		--exclude='dist' \
		--exclude='.git' \
		--exclude='.DS_Store' \
		--exclude='._*' \
		-czvf cdp-bridge-$(TIMESTAMP).tar.gz cdp-bridge/ proto/ && \
	ls -lh cdp-bridge-$(TIMESTAMP).tar.gz

# 清理所有构建产物
clean:
	rm -rf dist node_modules
	cd src-tauri && cargo clean
