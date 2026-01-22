.PHONY: pack clean proto

# 重新生成 Rust proto 代码（修改 proto/tunnel.proto 后执行）
proto:
	../scripts/rebuild-proto.sh rust

# 打包源码（传输到其他机器构建）
pack:
	$(eval TIMESTAMP := $(shell date +%Y%m%d-%H%M%S))
	cd .. && tar --exclude='node_modules' \
		--exclude='src-tauri/target' \
		--exclude='dist' \
		--exclude='.git' \
		--exclude='.DS_Store' \
		-czvf cdp-bridge-$(TIMESTAMP).tar.gz cdp-bridge/ && \
	ls -lh cdp-bridge-$(TIMESTAMP).tar.gz

# 清理所有构建产物
clean:
	rm -rf dist node_modules
	cd src-tauri && cargo clean
