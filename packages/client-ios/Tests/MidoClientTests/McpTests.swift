import XCTest
@testable import MidoClient

final class McpTests: XCTestCase {
  func testMcpCapabilityModelsDecodeResourcesAndPrompts() throws {
    let resource = try JSONDecoder.mido.decode(McpResource.self, from: Data("{\"uri\":\"memo://one\",\"name\":\"One\",\"mimeType\":\"text/plain\"}".utf8))
    XCTAssertEqual(resource.uri, "memo://one")
    let prompt = try JSONDecoder.mido.decode(McpPromptResult.self, from: Data("{\"messages\":[{\"role\":\"user\",\"content\":{\"type\":\"text\",\"text\":\"Hello\"}}]}".utf8))
    XCTAssertEqual(prompt.messages.first?.role, "user")
    XCTAssertEqual(prompt.messages.first?.content.objectValue?["text"], .string("Hello"))
  }

  func testRequestOptionsExposeProgressAndCancellationFriendlyShape() {
    let options = McpRequestOptions(timeout: 2, onProgress: { _ in })
    XCTAssertEqual(options.timeout, 2)
    XCTAssertNotNil(options.onProgress)
  }

  func testTasksAndCompletionModelsDecode() throws {
    let task = try JSONDecoder.mido.decode(McpTask.self, from: Data("{\"taskId\":\"task-1\",\"status\":\"working\"}".utf8))
    XCTAssertEqual(task.taskId, "task-1")
    let completion = try JSONDecoder.mido.decode(McpCompletionResult.self, from: Data("{\"completion\":{\"values\":[\"a\",\"b\"]}}".utf8))
    XCTAssertEqual(completion.completion.values, ["a", "b"])
  }

  func testMapsMcpToolsToClientAutoTools() async throws {
    let client = FakeMcpClient()
    let tools = try await createMcpClientTools(client, options: McpClientToolOptions(namePrefix: "device_"))

    XCTAssertEqual(tools.count, 1)
    XCTAssertEqual(tools[0].definition.name, "device_lookup")
    XCTAssertEqual(tools[0].definition.executionPolicy, .clientAuto)
    let output = try await tools[0].execute!(["query": "coffee"], ClientToolExecutionContext(
      runId: "run-1",
      sharedState: [:],
      toolCall: ToolCallSnapshot(
        runId: "run-1",
        messageId: "message-1",
        toolCallId: "tool-1",
        toolId: "client:device_lookup",
        toolName: "device_lookup",
        modelName: "client__device_lookup",
        toolRuntime: .client,
        executionPolicy: .clientAuto,
        args: ["query": "coffee"],
        createdAt: "2026-12-06T00:00:00.000Z",
        status: .pending
      )
    ))

    XCTAssertEqual(output, ["result": "coffee"])
    let calls = await client.calls()
    XCTAssertEqual(calls, ["coffee"])
  }
}

private actor FakeMcpClient: McpToolClient {
  private var recordedCalls: [String] = []

  func listTools(cursor: String?) async throws -> McpToolPage {
    McpToolPage(tools: [
      McpTool(
        name: "lookup",
        description: "Look up a value.",
        inputSchema: ["type": "object"]
      )
    ])
  }

  func callTool(name: String, arguments: JSONObject?) async throws -> JSONValue {
    recordedCalls.append(arguments?["query"]?.stringValue ?? "")
    return ["result": arguments?["query"] ?? .null]
  }

  func calls() -> [String] {
    recordedCalls
  }
}
