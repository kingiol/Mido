import Foundation

public struct McpTool: Codable, Equatable, Sendable {
  public var name: String
  public var description: String?
  public var inputSchema: JSONSchema

  public init(name: String, description: String? = nil, inputSchema: JSONSchema) {
    self.name = name
    self.description = description
    self.inputSchema = inputSchema
  }
}

public struct McpToolPage: Codable, Equatable, Sendable {
  public var tools: [McpTool]
  public var nextCursor: String?

  public init(tools: [McpTool], nextCursor: String? = nil) {
    self.tools = tools
    self.nextCursor = nextCursor
  }
}

public struct McpResource: Codable, Equatable, Sendable {
  public var uri: String
  public var name: String
  public var title: String?
  public var description: String?
  public var mimeType: String?
  public var size: Int?

  public init(uri: String, name: String, title: String? = nil, description: String? = nil, mimeType: String? = nil, size: Int? = nil) {
    self.uri = uri
    self.name = name
    self.title = title
    self.description = description
    self.mimeType = mimeType
    self.size = size
  }
}

public struct McpResourceTemplate: Codable, Equatable, Sendable {
  public var uriTemplate: String
  public var name: String
  public var title: String?
  public var description: String?
  public var mimeType: String?

  public init(uriTemplate: String, name: String, title: String? = nil, description: String? = nil, mimeType: String? = nil) {
    self.uriTemplate = uriTemplate
    self.name = name
    self.title = title
    self.description = description
    self.mimeType = mimeType
  }
}

public struct McpResourceContents: Codable, Equatable, Sendable {
  public var uri: String
  public var mimeType: String?
  public var text: String?
  public var blob: String?

  public init(uri: String, mimeType: String? = nil, text: String? = nil, blob: String? = nil) {
    self.uri = uri
    self.mimeType = mimeType
    self.text = text
    self.blob = blob
  }
}

public struct McpResourcePage: Codable, Equatable, Sendable {
  public var resources: [McpResource]
  public var nextCursor: String?

  public init(resources: [McpResource], nextCursor: String? = nil) {
    self.resources = resources
    self.nextCursor = nextCursor
  }
}

public struct McpResourceTemplatePage: Codable, Equatable, Sendable {
  public var resourceTemplates: [McpResourceTemplate]
  public var nextCursor: String?

  public init(resourceTemplates: [McpResourceTemplate], nextCursor: String? = nil) {
    self.resourceTemplates = resourceTemplates
    self.nextCursor = nextCursor
  }
}

public struct McpPromptArgument: Codable, Equatable, Sendable {
  public var name: String
  public var description: String?
  public var required: Bool?

  public init(name: String, description: String? = nil, required: Bool? = nil) {
    self.name = name
    self.description = description
    self.required = required
  }
}

public struct McpPrompt: Codable, Equatable, Sendable {
  public var name: String
  public var title: String?
  public var description: String?
  public var arguments: [McpPromptArgument]?

  public init(name: String, title: String? = nil, description: String? = nil, arguments: [McpPromptArgument]? = nil) {
    self.name = name
    self.title = title
    self.description = description
    self.arguments = arguments
  }
}

public struct McpPromptMessage: Codable, Equatable, Sendable {
  public var role: String
  public var content: JSONValue

  public init(role: String, content: JSONValue) {
    self.role = role
    self.content = content
  }
}

public struct McpPromptResult: Codable, Equatable, Sendable {
  public var description: String?
  public var messages: [McpPromptMessage]

  public init(description: String? = nil, messages: [McpPromptMessage]) {
    self.description = description
    self.messages = messages
  }
}

public struct McpPromptPage: Codable, Equatable, Sendable {
  public var prompts: [McpPrompt]
  public var nextCursor: String?

  public init(prompts: [McpPrompt], nextCursor: String? = nil) {
    self.prompts = prompts
    self.nextCursor = nextCursor
  }
}

public struct McpCompletionResult: Codable, Equatable, Sendable {
  public var completion: McpCompletionValues

  public init(completion: McpCompletionValues) {
    self.completion = completion
  }
}

public struct McpCompletionValues: Codable, Equatable, Sendable {
  public var values: [String]
  public var total: Int?
  public var hasMore: Bool?

  public init(values: [String], total: Int? = nil, hasMore: Bool? = nil) {
    self.values = values
    self.total = total
    self.hasMore = hasMore
  }
}

public struct McpTask: Codable, Equatable, Sendable {
  public var taskId: String
  public var status: String
  public var statusMessage: String?
  public var pollInterval: Double?

  public init(taskId: String, status: String, statusMessage: String? = nil, pollInterval: Double? = nil) {
    self.taskId = taskId
    self.status = status
    self.statusMessage = statusMessage
    self.pollInterval = pollInterval
  }
}

public struct McpTaskPage: Codable, Equatable, Sendable {
  public var tasks: [McpTask]
  public var nextCursor: String?

  public init(tasks: [McpTask], nextCursor: String? = nil) {
    self.tasks = tasks
    self.nextCursor = nextCursor
  }
}

public struct McpNotification: Codable, Equatable, Sendable {
  public var method: String
  public var params: JSONValue?

  public init(method: String, params: JSONValue? = nil) {
    self.method = method
    self.params = params
  }
}

public struct McpElicitationRequest: Codable, Equatable, Sendable {
  public var message: String
  public var mode: String?
  public var requestedSchema: JSONSchema?
  public var url: String?
  public var elicitationId: String?

  public init(message: String, mode: String? = nil, requestedSchema: JSONSchema? = nil, url: String? = nil, elicitationId: String? = nil) {
    self.message = message
    self.mode = mode
    self.requestedSchema = requestedSchema
    self.url = url
    self.elicitationId = elicitationId
  }
}

public struct McpElicitationResult: Codable, Equatable, Sendable {
  public var action: String
  public var content: JSONObject?

  public init(action: String, content: JSONObject? = nil) {
    self.action = action
    self.content = content
  }
}

public struct McpProgressUpdate: Codable, Equatable, Sendable {
  public var progress: Double
  public var total: Double?
  public var message: String?

  public init(progress: Double, total: Double? = nil, message: String? = nil) {
    self.progress = progress
    self.total = total
    self.message = message
  }
}

public struct McpRequestOptions: Sendable {
  public var timeout: Double?
  public var onProgress: (@Sendable (McpProgressUpdate) -> Void)?

  public init(timeout: Double? = nil, onProgress: (@Sendable (McpProgressUpdate) -> Void)? = nil) {
    self.timeout = timeout
    self.onProgress = onProgress
  }
}

public typealias McpElicitationHandler = @Sendable (McpElicitationRequest) async throws -> McpElicitationResult
public typealias McpNotificationHandler = @Sendable (McpNotification) -> Void

public enum McpConnectionState: String, Codable, Equatable, Sendable {
  case idle
  case connecting
  case ready
  case reconnecting
  case closed
  case failed
}

public struct McpConnectionStatus: Codable, Equatable, Sendable {
  public var state: McpConnectionState
  public var url: String
  public var lastError: String?

  public init(state: McpConnectionState, url: String, lastError: String? = nil) {
    self.state = state
    self.url = url
    self.lastError = lastError
  }
}

public enum McpClientError: Error, Equatable, Sendable {
  case invalidResponse
  case requestFailed(String)
  case protocolError(String)
  case unsupported(String)
  case cancelled
}

public protocol McpToolClient: Sendable {
  func listTools(cursor: String?) async throws -> McpToolPage
  func callTool(name: String, arguments: JSONObject?) async throws -> JSONValue
}

public extension McpToolClient {
  func callTool(name: String, arguments: JSONObject?, options: McpRequestOptions) async throws -> JSONValue {
    try await callTool(name: name, arguments: arguments)
  }

  func listResources(cursor: String?) async throws -> McpResourcePage {
    throw McpClientError.unsupported("resources")
  }

  func listResourceTemplates(cursor: String?) async throws -> McpResourceTemplatePage {
    throw McpClientError.unsupported("resource templates")
  }

  func readResource(uri: String) async throws -> [McpResourceContents] {
    throw McpClientError.unsupported("resource read")
  }

  func listPrompts(cursor: String?) async throws -> McpPromptPage {
    throw McpClientError.unsupported("prompts")
  }

  func getPrompt(name: String, arguments: [String: String]?) async throws -> McpPromptResult {
    throw McpClientError.unsupported("prompt get")
  }

  func subscribeResource(uri: String) async throws {
    throw McpClientError.unsupported("resource subscribe")
  }

  func unsubscribeResource(uri: String) async throws {
    throw McpClientError.unsupported("resource unsubscribe")
  }

  func completePrompt(name: String, argumentName: String, value: String) async throws -> McpCompletionResult {
    throw McpClientError.unsupported("prompt completion")
  }

  func listTasks(cursor: String?) async throws -> McpTaskPage {
    throw McpClientError.unsupported("tasks")
  }

  func getTask(taskId: String) async throws -> McpTask {
    throw McpClientError.unsupported("tasks")
  }

  func getTaskResult(taskId: String) async throws -> JSONValue {
    throw McpClientError.unsupported("tasks")
  }

  func cancelTask(taskId: String) async throws -> McpTask {
    throw McpClientError.unsupported("tasks")
  }
}

public struct McpClientToolOptions: Sendable {
  public var namePrefix: String
  public var timeoutMs: Double?

  public init(namePrefix: String = "mcp_", timeoutMs: Double? = nil) {
    self.namePrefix = namePrefix
    self.timeoutMs = timeoutMs
  }
}

public func listAllMcpTools(_ client: any McpToolClient) async throws -> [McpTool] {
  var tools: [McpTool] = []
  var cursor: String?
  repeat {
    let page = try await client.listTools(cursor: cursor)
    tools.append(contentsOf: page.tools)
    cursor = page.nextCursor
  } while cursor != nil
  return tools
}

public func listAllMcpResources(_ client: any McpToolClient) async throws -> [McpResource] {
  var resources: [McpResource] = []
  var cursor: String?
  repeat {
    let page = try await client.listResources(cursor: cursor)
    resources.append(contentsOf: page.resources)
    cursor = page.nextCursor
  } while cursor != nil
  return resources
}

public func listAllMcpPrompts(_ client: any McpToolClient) async throws -> [McpPrompt] {
  var prompts: [McpPrompt] = []
  var cursor: String?
  repeat {
    let page = try await client.listPrompts(cursor: cursor)
    prompts.append(contentsOf: page.prompts)
    cursor = page.nextCursor
  } while cursor != nil
  return prompts
}

public func listAllMcpTasks(_ client: any McpToolClient) async throws -> [McpTask] {
  var tasks: [McpTask] = []
  var cursor: String?
  repeat {
    let page = try await client.listTasks(cursor: cursor)
    tasks.append(contentsOf: page.tasks)
    cursor = page.nextCursor
  } while cursor != nil
  return tasks
}

public func createMcpClientTools(
  _ client: any McpToolClient,
  options: McpClientToolOptions = McpClientToolOptions()
) async throws -> [RegisteredClientTool] {
  let tools = try await listAllMcpTools(client)
  return tools.map { tool in
    let name = "\(options.namePrefix)\(tool.name)"
    return RegisteredClientTool(
      definition: ToolDefinition(
        name: name,
        modelName: nil,
        description: tool.description ?? "MCP tool \(tool.name)",
        inputSchema: tool.inputSchema,
        resultSchema: ["type": "object", "additionalProperties": true],
        executionPolicy: .clientAuto,
        timeoutMs: options.timeoutMs,
        metadata: ["mcp": .object(["remoteName": .string(tool.name)])]
      ),
      execute: { args, _ in
        try await client.callTool(name: tool.name, arguments: args)
      }
    )
  }
}

public actor ManagedMcpHttpClient: McpToolClient {
  public let url: URL
  private let session: URLSession
  private let clientName: String
  private let clientVersion: String
  private var requestID = 0
  private var sessionID: String?
  private var initialized = false
  private var currentStatus: McpConnectionStatus
  private var cachedTools: [String: McpTool] = [:]
  private let elicitationHandler: McpElicitationHandler?
  private let notificationHandler: McpNotificationHandler?

  public init(
    url: URL,
    clientName: String = "mido-client-ios",
    clientVersion: String = "0.1.0",
    session: URLSession = .shared,
    elicitationHandler: McpElicitationHandler? = nil,
    notificationHandler: McpNotificationHandler? = nil
  ) {
    self.url = url
    self.clientName = clientName
    self.clientVersion = clientVersion
    self.session = session
    self.elicitationHandler = elicitationHandler
    self.notificationHandler = notificationHandler
    self.currentStatus = McpConnectionStatus(state: .idle, url: url.absoluteString)
  }

  public func status() -> McpConnectionStatus {
    currentStatus
  }

  public func handleElicitation(_ request: McpElicitationRequest) async throws -> McpElicitationResult {
    if let elicitationHandler {
      return try await elicitationHandler(request)
    }
    return McpElicitationResult(action: "decline")
  }

  public func connect() async throws {
    guard !initialized else { return }
    currentStatus = McpConnectionStatus(state: .connecting, url: url.absoluteString)
    do {
      let result = try await request(
        method: "initialize",
        params: [
          "protocolVersion": .string("2025-06-18"),
          "capabilities": .object([:]),
          "clientInfo": .object([
            "name": .string(clientName),
            "version": .string(clientVersion)
          ])
        ]
      )
      guard result.objectValue?["serverInfo"] != nil else {
        throw McpClientError.protocolError("initialize response missing serverInfo")
      }
      initialized = true
      _ = try? await request(method: "notifications/initialized", params: [:])
      currentStatus = McpConnectionStatus(state: .ready, url: url.absoluteString)
    } catch {
      currentStatus = McpConnectionStatus(
        state: .failed,
        url: url.absoluteString,
        lastError: String(describing: error)
      )
      throw error
    }
  }

  public func reconnect() async throws {
    await close()
    currentStatus = McpConnectionStatus(state: .reconnecting, url: url.absoluteString)
    try await connect()
  }

  public func close() async {
    initialized = false
    sessionID = nil
    cachedTools.removeAll()
    currentStatus = McpConnectionStatus(state: .closed, url: url.absoluteString)
  }

  public func refreshTools() async throws -> (tools: [McpTool], added: [McpTool], updated: [McpTool], removed: [McpTool], unchanged: [McpTool]) {
    let tools = try await listAllMcpTools(self)
    let next = Dictionary(uniqueKeysWithValues: tools.map { ($0.name, $0) })
    let added = tools.filter { cachedTools[$0.name] == nil }
    let updated = tools.filter { cachedTools[$0.name] != nil && cachedTools[$0.name] != $0 }
    let removed = cachedTools.values.filter { next[$0.name] == nil }
    let unchanged = tools.filter { cachedTools[$0.name] == $0 }
    cachedTools = next
    return (tools, added, updated, removed, unchanged)
  }

  public func listTools(cursor: String? = nil) async throws -> McpToolPage {
    try await ensureConnected()
    do {
      let result = try await request(
        method: "tools/list",
        params: cursor.map { ["cursor": .string($0)] } ?? [:]
      )
      guard let object = result.objectValue else {
        throw McpClientError.protocolError("tools/list result is not an object")
      }
      let data = try JSONEncoder.mido.encode(JSONValue.object(object))
      return try JSONDecoder.mido.decode(McpToolPage.self, from: data)
    } catch {
      try await reconnect()
      let result = try await request(
        method: "tools/list",
        params: cursor.map { ["cursor": .string($0)] } ?? [:]
      )
      guard let object = result.objectValue else {
        throw McpClientError.protocolError("tools/list result is not an object")
      }
      let data = try JSONEncoder.mido.encode(JSONValue.object(object))
      return try JSONDecoder.mido.decode(McpToolPage.self, from: data)
    }
  }

  public func callTool(name: String, arguments: JSONObject? = nil) async throws -> JSONValue {
    try await callTool(name: name, arguments: arguments, options: McpRequestOptions())
  }

  public func callTool(name: String, arguments: JSONObject? = nil, options: McpRequestOptions) async throws -> JSONValue {
    try await ensureConnected()
    do {
      return try await request(
        method: "tools/call",
        params: [
          "name": .string(name),
          "arguments": arguments.map(JSONValue.object) ?? .object([:])
        ],
        options: options
      )
    } catch {
      if Task.isCancelled { throw McpClientError.cancelled }
      try await reconnect()
      return try await request(
        method: "tools/call",
        params: [
          "name": .string(name),
          "arguments": arguments.map(JSONValue.object) ?? .object([:])
        ],
        options: options
      )
    }
  }

  public func listResources(cursor: String? = nil) async throws -> McpResourcePage {
    try await ensureConnected()
    let result = try await request(method: "resources/list", params: cursor.map { ["cursor": .string($0)] } ?? [:])
    return try decodeResult(result, as: McpResourcePage.self)
  }

  public func listResourceTemplates(cursor: String? = nil) async throws -> McpResourceTemplatePage {
    try await ensureConnected()
    let result = try await request(method: "resources/templates/list", params: cursor.map { ["cursor": .string($0)] } ?? [:])
    return try decodeResult(result, as: McpResourceTemplatePage.self)
  }

  public func readResource(uri: String) async throws -> [McpResourceContents] {
    try await ensureConnected()
    let result = try await request(method: "resources/read", params: ["uri": .string(uri)])
    guard let contents = result.objectValue?["contents"] else {
      throw McpClientError.protocolError("resources/read result missing contents")
    }
    return try decode(contents, as: [McpResourceContents].self)
  }

  public func listPrompts(cursor: String? = nil) async throws -> McpPromptPage {
    try await ensureConnected()
    let result = try await request(method: "prompts/list", params: cursor.map { ["cursor": .string($0)] } ?? [:])
    return try decodeResult(result, as: McpPromptPage.self)
  }

  public func getPrompt(name: String, arguments: [String: String]? = nil) async throws -> McpPromptResult {
    try await ensureConnected()
    let argumentValues = arguments?.reduce(into: JSONObject()) { partialResult, item in
      partialResult[item.key] = .string(item.value)
    } ?? [:]
    let result = try await request(method: "prompts/get", params: [
      "name": .string(name),
      "arguments": .object(argumentValues)
    ])
    return try decodeResult(result, as: McpPromptResult.self)
  }

  public func subscribeResource(uri: String) async throws {
    try await ensureConnected()
    _ = try await request(method: "resources/subscribe", params: ["uri": .string(uri)])
  }

  public func unsubscribeResource(uri: String) async throws {
    try await ensureConnected()
    _ = try await request(method: "resources/unsubscribe", params: ["uri": .string(uri)])
  }

  public func completePrompt(name: String, argumentName: String, value: String) async throws -> McpCompletionResult {
    try await ensureConnected()
    let result = try await request(method: "completion/complete", params: [
      "ref": .object(["type": .string("ref/prompt"), "name": .string(name)]),
      "argument": .object(["name": .string(argumentName), "value": .string(value)])
    ])
    return try decodeResult(result, as: McpCompletionResult.self)
  }

  public func listTasks(cursor: String? = nil) async throws -> McpTaskPage {
    try await ensureConnected()
    let result = try await request(method: "tasks/list", params: cursor.map { ["cursor": .string($0)] } ?? [:])
    return try decodeResult(result, as: McpTaskPage.self)
  }

  public func getTask(taskId: String) async throws -> McpTask {
    try await ensureConnected()
    let result = try await request(method: "tasks/get", params: ["taskId": .string(taskId)])
    return try decodeResult(result, as: McpTask.self)
  }

  public func getTaskResult(taskId: String) async throws -> JSONValue {
    try await ensureConnected()
    return try await request(method: "tasks/result", params: ["taskId": .string(taskId)])
  }

  public func cancelTask(taskId: String) async throws -> McpTask {
    try await ensureConnected()
    let result = try await request(method: "tasks/cancel", params: ["taskId": .string(taskId)])
    return try decodeResult(result, as: McpTask.self)
  }

  private func ensureConnected() async throws {
    if !initialized {
      try await connect()
    }
  }

  private func request(method: String, params: JSONObject, options: McpRequestOptions = McpRequestOptions()) async throws -> JSONValue {
    requestID += 1
    var request = URLRequest(url: url)
    request.httpMethod = "POST"
    request.setValue("application/json", forHTTPHeaderField: "content-type")
    request.setValue("application/json, text/event-stream", forHTTPHeaderField: "accept")
    if let timeout = options.timeout {
      request.timeoutInterval = timeout
    }
    if let sessionID {
      request.setValue(sessionID, forHTTPHeaderField: "mcp-session-id")
    }
    request.httpBody = try JSONEncoder.mido.encode(JSONValue.object([
      "jsonrpc": .string("2.0"),
      "id": .number(Double(requestID)),
      "method": .string(method),
      "params": .object(params)
    ]))
    let (data, response): (Data, URLResponse)
    do {
      (data, response) = try await withTaskCancellationHandler {
        try await session.data(for: request)
      } onCancel: {
        // URLSession observes task cancellation through the structured async call.
      }
    } catch is CancellationError {
      throw McpClientError.cancelled
    } catch {
      throw McpClientError.requestFailed(String(describing: error))
    }
    guard let httpResponse = response as? HTTPURLResponse else {
      throw McpClientError.invalidResponse
    }
    guard (200..<300).contains(httpResponse.statusCode) else {
      throw McpClientError.requestFailed("MCP request failed with status \(httpResponse.statusCode)")
    }
    if let value = httpResponse.value(forHTTPHeaderField: "mcp-session-id") {
      sessionID = value
    }
    let payload = try decodeMcpPayload(data, onProgress: options.onProgress, onNotification: notificationHandler)
    if let error = payload.objectValue?["error"] {
      throw McpClientError.protocolError(String(describing: error))
    }
    return payload.objectValue?["result"] ?? payload
  }
}

private func decodeMcpPayload(
  _ data: Data,
  onProgress: (@Sendable (McpProgressUpdate) -> Void)? = nil,
  onNotification: McpNotificationHandler? = nil
) throws -> JSONValue {
  if let value = try? JSONDecoder.mido.decode(JSONValue.self, from: data) {
    return value
  }
  guard let text = String(data: data, encoding: .utf8) else {
    throw McpClientError.invalidResponse
  }
  let lines = text.split(separator: "\n")
  var lastPayload: JSONValue?
  for line in lines {
    let trimmed = line.trimmingCharacters(in: .whitespaces)
    guard trimmed.hasPrefix("data:") else { continue }
    let payload = trimmed.dropFirst(5).trimmingCharacters(in: .whitespaces)
    guard let payloadData = payload.data(using: .utf8), let value = try? JSONDecoder.mido.decode(JSONValue.self, from: payloadData) else { continue }
    if value.objectValue?["method"]?.stringValue == "notifications/progress",
       let params = value.objectValue?["params"],
       let progress = try? decode(params, as: McpProgressUpdate.self) {
      onProgress?(progress)
    } else if let method = value.objectValue?["method"]?.stringValue {
      onNotification?(McpNotification(method: method, params: value.objectValue?["params"]))
    } else {
      lastPayload = value
    }
  }
  guard let payload = lastPayload else {
    throw McpClientError.invalidResponse
  }
  return payload
}

private func decodeResult<T: Decodable>(_ value: JSONValue, as type: T.Type) throws -> T {
  try decode(value, as: type)
}

private func decode<T: Decodable>(_ value: JSONValue, as type: T.Type) throws -> T {
  let data = try JSONEncoder.mido.encode(value)
  return try JSONDecoder.mido.decode(type, from: data)
}
