# AXIOM API IMPLEMENTATION RULES

## Purpose

This document defines rules for implementing external interfaces (REST, WebSocket, gRPC, CLI) in AXIOM.  
The goal is to ensure that transport protocols remain replaceable and do not influence the internal architecture of the system.

The API layer must act strictly as a translation boundary between the external world and AXIOM's internal model.

---

## Core Principle

**AXIOM modules must not depend on transport protocols.**

Modules, core logic, and internal interfaces must remain independent from:

- HTTP
    
- WebSocket
    
- gRPC
    
- CLI
    
- serialization formats (JSON, protobuf, etc.)
    

Transport-specific logic is confined to runtime adapters.

---

## Architectural Boundary

The system is divided into three interaction layers:

1. **Modules**
    
    - Implement domain logic.
        
    - Operate using commands, events, and internal queries.
        
    - Must not import or reference transport libraries.
        
2. **Internal Interfaces**
    
    - Define commands, events, and query contracts.
        
    - Represent the canonical interaction language of AXIOM.
        
    - Serve as the stable boundary between core logic and runtime.
        
3. **Runtime Adapters**
    
    - Translate external protocols into internal commands/events.
        
    - Responsible for request parsing, authentication, serialization, and transport handling.
        

External communication must pass through this pipeline:

External Protocol → Adapter → Internal Interface → Module

---

## Command–Event Model

All interactions with AXIOM must follow one of three patterns:

### Commands

Actions that request a state change.

Examples:

- `StartSensor`
    
- `StopActuator`
    
- `ExecuteControlCommand`
    

Commands originate from external clients and are translated by adapters.

### Queries

Requests for current state without side effects.

Examples:

- `GetSensorState`
    
- `GetSystemStatus`
    

Queries must remain deterministic and free of mutations.

### Events

Notifications emitted by the system.

Examples:

- `FrameDetected`
    
- `SensorStateChanged`
    
- `ControlLoopUpdate`
    

Events may be streamed to clients through WebSocket or other streaming protocols.

---

## API Layer Responsibilities

Adapters must handle:

- request parsing
    
- authentication and authorization
    
- protocol translation
    
- serialization/deserialization
    
- connection lifecycle
    
- streaming delivery
    

Adapters must not implement domain logic.

---

## Stability Requirements

Internal interfaces must change less frequently than transport implementations.

Protocols may evolve, but commands, queries, and events represent the canonical API of AXIOM.

---

## Implementation Guideline

When introducing new functionality:

1. Define the internal command/query/event.
    
2. Implement behavior in the module.
    
3. Expose the functionality through runtime adapters.
    

External APIs must never be designed first.

---

## Anti-Patterns (Forbidden)

The following patterns are considered architectural violations:

- Modules importing HTTP or WebSocket libraries
    
- Domain logic implemented inside API handlers
    
- Protocol payloads directly used as internal data structures
    
- Business logic embedded in adapters
    

---

## Protocol Strategy

Multiple protocols may coexist simultaneously.

Typical roles:

- REST — configuration and state queries
    
- WebSocket — event streams and realtime updates
    
- CLI — operational control
    
- gRPC — optional service-to-service communication
    

Adapters translate each protocol into the same internal command/event system.

---

## Design Objective

The AXIOM core must remain functional even if all external protocols are replaced.

A correct implementation allows the runtime layer to be rewritten without modifying modules or internal interfaces.