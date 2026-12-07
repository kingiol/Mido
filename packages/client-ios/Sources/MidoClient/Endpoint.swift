import Foundation

public enum AgentEndpointKind: String, Codable, Equatable, Sendable {
  case local
  case remote
}

public struct AgentEndpoint: Codable, Equatable, Sendable {
  public var id: String
  public var kind: AgentEndpointKind
  public var baseURL: URL
  public var headers: [String: String]

  public init(id: String, kind: AgentEndpointKind, baseURL: URL, headers: [String: String] = [:]) {
    self.id = id
    self.kind = kind
    self.baseURL = baseURL
    self.headers = headers
  }
}

public extension URLSessionSSETransport {
  init(endpoint: AgentEndpoint, session: URLSession = .shared) {
    let baseURL = endpoint.baseURL.absoluteString.hasSuffix("/")
      ? endpoint.baseURL
      : endpoint.baseURL.appendingPathComponent("")
    self.init(
      runURL: baseURL.appendingPathComponent("api/run"),
      resumeURL: baseURL.appendingPathComponent("api/resume"),
      cancelURL: baseURL.appendingPathComponent("api/cancel"),
      headers: endpoint.headers,
      session: session
    )
  }
}
